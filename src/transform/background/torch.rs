//! Reads the tensors of a PyTorch checkpoint (`torch.save`'s zip: a pickled state dict in
//! `*/data.pkl` and one raw little-endian storage per tensor in `*/data/<key>`). Only the
//! slice of the pickle protocol a state dict uses is understood; anything else is an error.

use std::collections::HashMap;
use std::io::{self, Cursor};

use zip::ZipArchive;

/// One tensor as it is stored: its storage's dtype and key, and where it lies in it.
#[derive(Clone)]
struct Stored {
    dtype: Dtype,
    key: String,
    offset: usize,
    shape: Vec<usize>,
}

#[derive(Clone, Copy)]
enum Dtype {
    F32,
    F16,
    Bf16,
    /// Integer or boolean, such as BatchNorm's `num_batches_tracked`: not read.
    Other,
}

impl Dtype {
    fn from_storage(name: &str) -> Self {
        match name {
            "FloatStorage" => Self::F32,
            "HalfStorage" => Self::F16,
            "BFloat16Storage" => Self::Bf16,
            _ => Self::Other,
        }
    }

    fn size(self) -> usize {
        match self {
            Self::F32 => 4,
            Self::F16 | Self::Bf16 => 2,
            Self::Other => 0,
        }
    }

    fn decode(self, raw: &[u8]) -> Vec<f32> {
        match self {
            Self::Other => Vec::new(),
            Self::F32 => raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect(),
            Self::F16 => raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f16_to_f32(u16::from_le_bytes(*b)))
                .collect(),
            Self::Bf16 => raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f32::from_bits((u16::from_le_bytes(*b) as u32) << 16))
                .collect(),
        }
    }
}

pub(super) fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let frac = (h & 0x3ff) as u32;
    let bits = match (exp, frac) {
        (0, 0) => sign,
        (0, _) => {
            // Subnormal: normalise the fraction.
            let shift = frac.leading_zeros() - 21;
            sign | ((113 - shift) << 23) | ((frac << (shift + 1)) & 0x3ff) << 13
        }
        (0x1f, _) => sign | 0x7f80_0000 | (frac << 13),
        _ => sign | ((exp + 112) << 23) | (frac << 13),
    };
    f32::from_bits(bits)
}

fn bad(what: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("The background model is damaged ({what})"),
    )
}

/// Every floating-point tensor in the checkpoint, by name, with DataParallel's `module.`
/// prefix taken off.
/// A tensor's shape and values.
pub type Tensor = (Vec<usize>, Vec<f32>);

pub fn tensors(bytes: &[u8]) -> io::Result<HashMap<String, Tensor>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(bad)?;
    // Some published checkpoints were edited after saving and fail zip's CRC check, so entries
    // are sliced straight out of the bytes; they are stored, never compressed.
    let mut entries = HashMap::new();
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).map_err(bad)?;
        let start = file.data_start().ok_or_else(|| bad("entry"))? as usize;
        let len = file.compressed_size() as usize;
        let data = bytes.get(start..start + len).ok_or_else(|| bad("entry"))?;
        let name = file.name().map_err(bad)?.into_owned();
        entries.insert(name, data);
    }
    let (pickle_name, pickle) = entries
        .iter()
        .find(|(name, _)| name.ends_with("data.pkl"))
        .ok_or_else(|| bad("no data.pkl"))?;
    let root = pickle_name.trim_end_matches("data.pkl");
    let stored = Unpickler::new(pickle).run()?;
    let mut out = HashMap::new();
    for (name, t) in stored {
        if let Dtype::Other = t.dtype {
            continue;
        }
        let storage = entries
            .get(format!("{root}data/{}", t.key).as_str())
            .ok_or_else(|| bad(&name))?;
        let count: usize = t.shape.iter().product();
        let size = t.dtype.size();
        let raw = storage
            .get(t.offset * size..(t.offset + count) * size)
            .ok_or_else(|| bad(&name))?;
        let name = name.strip_prefix("module.").unwrap_or(&name).to_owned();
        out.insert(name, (t.shape, t.dtype.decode(raw)));
    }
    Ok(out)
}

#[derive(Clone)]
enum Value {
    None,
    Bool,
    Int(i64),
    Str(String),
    Tuple(Vec<Value>),
    Global(String),
    Dict(Vec<(Value, Value)>),
    Storage(Dtype, String),
    Tensor(Box<Stored>),
    Mark,
}

struct Unpickler<'a> {
    data: &'a [u8],
    at: usize,
    stack: Vec<Value>,
    memo: HashMap<u32, Value>,
}

impl<'a> Unpickler<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            stack: Vec::new(),
            memo: HashMap::new(),
        }
    }

    fn bytes(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let out = self
            .data
            .get(self.at..self.at + n)
            .ok_or_else(|| bad("pickle ends early"))?;
        self.at += n;
        Ok(out)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(
            *self.bytes(2)?.first_chunk().ok_or_else(|| bad("u16"))?,
        ))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(
            *self.bytes(4)?.first_chunk().ok_or_else(|| bad("u32"))?,
        ))
    }

    fn line(&mut self) -> io::Result<String> {
        let rest = &self.data[self.at..];
        let end = rest
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| bad("pickle line"))?;
        self.at += end + 1;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    fn pop(&mut self) -> io::Result<Value> {
        self.stack.pop().ok_or_else(|| bad("pickle stack"))
    }

    fn pop_mark(&mut self) -> io::Result<Vec<Value>> {
        let mark = self
            .stack
            .iter()
            .rposition(|v| match v {
                Value::Mark => true,
                Value::None
                | Value::Bool
                | Value::Int(_)
                | Value::Str(_)
                | Value::Tuple(_)
                | Value::Global(_)
                | Value::Dict(_)
                | Value::Storage(..)
                | Value::Tensor(_) => false,
            })
            .ok_or_else(|| bad("pickle mark"))?;
        let items = self.stack.split_off(mark + 1);
        self.stack.pop();
        Ok(items)
    }

    fn top_dict(&mut self) -> io::Result<&mut Vec<(Value, Value)>> {
        match self.stack.last_mut() {
            Some(Value::Dict(items)) => Ok(items),
            _ => Err(bad("pickle setitems")),
        }
    }

    fn run(mut self) -> io::Result<Vec<(String, Stored)>> {
        loop {
            match self.u8()? {
                0x80 => {
                    self.u8()?;
                }
                0x95 => {
                    self.bytes(8)?;
                }
                b'}' => self.stack.push(Value::Dict(Vec::new())),
                b')' => self.stack.push(Value::Tuple(Vec::new())),
                b'(' => self.stack.push(Value::Mark),
                b'N' => self.stack.push(Value::None),
                0x88 | 0x89 => self.stack.push(Value::Bool),
                b'K' => {
                    let v = self.u8()?;
                    self.stack.push(Value::Int(v.into()));
                }
                b'M' => {
                    let v = self.u16()?;
                    self.stack.push(Value::Int(v.into()));
                }
                b'J' => {
                    let v = self.u32()? as i32;
                    self.stack.push(Value::Int(v.into()));
                }
                0x8a => {
                    let n = self.u8()? as usize;
                    let raw = self.bytes(n)?;
                    let mut buf = [0u8; 8];
                    buf[..n.min(8)].copy_from_slice(&raw[..n.min(8)]);
                    self.stack.push(Value::Int(i64::from_le_bytes(buf)));
                }
                b'X' => {
                    let n = self.u32()? as usize;
                    let s = String::from_utf8_lossy(self.bytes(n)?).into_owned();
                    self.stack.push(Value::Str(s));
                }
                0x8c => {
                    let n = self.u8()? as usize;
                    let s = String::from_utf8_lossy(self.bytes(n)?).into_owned();
                    self.stack.push(Value::Str(s));
                }
                b'c' => {
                    let module = self.line()?;
                    let name = self.line()?;
                    self.stack.push(Value::Global(format!("{module}.{name}")));
                }
                0x93 => {
                    let name = self.pop()?;
                    let module = self.pop()?;
                    let (Value::Str(module), Value::Str(name)) = (module, name) else {
                        return Err(bad("pickle global"));
                    };
                    self.stack.push(Value::Global(format!("{module}.{name}")));
                }
                b'q' => {
                    let i = self.u8()?.into();
                    self.memoize(i)?;
                }
                b'r' => {
                    let i = self.u32()?;
                    self.memoize(i)?;
                }
                0x94 => {
                    let i = self.memo.len() as u32;
                    self.memoize(i)?;
                }
                b'h' => {
                    let i = self.u8()?.into();
                    self.recall(i)?;
                }
                b'j' => {
                    let i = self.u32()?;
                    self.recall(i)?;
                }
                b't' => {
                    let items = self.pop_mark()?;
                    self.stack.push(Value::Tuple(items));
                }
                op @ 0x85..=0x87 => {
                    let n = (op - 0x84) as usize;
                    if self.stack.len() < n {
                        return Err(bad("pickle tuple"));
                    }
                    let items = self.stack.split_off(self.stack.len() - n);
                    self.stack.push(Value::Tuple(items));
                }
                b'Q' => {
                    let id = self.pop()?;
                    self.stack.push(storage(id)?);
                }
                b'R' => {
                    let args = self.pop()?;
                    let func = self.pop()?;
                    self.stack.push(reduce(func, args)?);
                }
                b'b' => {
                    // BUILD sets an object's state; tensors and dicts here need none.
                    self.pop()?;
                }
                b's' => {
                    let value = self.pop()?;
                    let key = self.pop()?;
                    self.top_dict()?.push((key, value));
                }
                b'u' => {
                    let items = self.pop_mark()?;
                    let mut pairs = items.into_iter();
                    let dict = self.top_dict()?;
                    while let (Some(k), Some(v)) = (pairs.next(), pairs.next()) {
                        dict.push((k, v));
                    }
                }
                b'.' => break,
                op => return Err(bad(format!("pickle opcode {op:#x}"))),
            }
        }
        let Some(Value::Dict(items)) = self.stack.pop() else {
            return Err(bad("not a state dict"));
        };
        Ok(items
            .into_iter()
            .filter_map(|(k, v)| match (k, v) {
                (Value::Str(name), Value::Tensor(t)) => Some((name, *t)),
                _ => None,
            })
            .collect())
    }

    fn memoize(&mut self, i: u32) -> io::Result<()> {
        let top = self.stack.last().ok_or_else(|| bad("pickle memo"))?.clone();
        self.memo.insert(i, top);
        Ok(())
    }

    fn recall(&mut self, i: u32) -> io::Result<()> {
        let v = self.memo.get(&i).ok_or_else(|| bad("pickle memo"))?.clone();
        self.stack.push(v);
        Ok(())
    }
}

/// `('storage', torch.<Dtype>Storage, key, location, numel)` from BINPERSID.
fn storage(id: Value) -> io::Result<Value> {
    let Value::Tuple(parts) = id else {
        return Err(bad("persistent id"));
    };
    match parts.as_slice() {
        [Value::Str(kind), Value::Global(class), Value::Str(key), ..] if kind == "storage" => {
            let name = class.rsplit('.').next().unwrap_or_default();
            let dtype = Dtype::from_storage(name);
            Ok(Value::Storage(dtype, key.clone()))
        }
        _ => Err(bad("persistent id")),
    }
}

fn ints(v: &Value) -> io::Result<Vec<usize>> {
    let Value::Tuple(items) = v else {
        return Err(bad("shape"));
    };
    items
        .iter()
        .map(|i| match i {
            Value::Int(n) => usize::try_from(*n).map_err(|_| bad("shape")),
            _ => Err(bad("shape")),
        })
        .collect()
}

fn reduce(func: Value, args: Value) -> io::Result<Value> {
    let Value::Global(name) = func else {
        return Err(bad("pickle reduce"));
    };
    let Value::Tuple(args) = args else {
        return Err(bad("pickle reduce"));
    };
    match name.as_str() {
        "collections.OrderedDict" => Ok(Value::Dict(Vec::new())),
        "torch._utils._rebuild_tensor_v2" => {
            let [
                Value::Storage(dtype, key),
                Value::Int(offset),
                shape,
                stride,
                ..,
            ] = args.as_slice()
            else {
                return Err(bad("tensor"));
            };
            let shape = ints(shape)?;
            let stride = ints(stride)?;
            // Only contiguous tensors: each stride is the product of the sizes after it.
            let mut expected = 1;
            for (size, step) in shape.iter().zip(&stride).rev() {
                if *size > 1 && *step != expected {
                    return Err(bad("strided tensor"));
                }
                expected *= size;
            }
            Ok(Value::Tensor(Box::new(Stored {
                dtype: *dtype,
                key: key.clone(),
                offset: usize::try_from(*offset).map_err(|_| bad("offset"))?,
                shape,
            })))
        }
        _ => Err(bad(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_widen_exactly() {
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x3555), 0.333_251_95);
        assert_eq!(f16_to_f32(0x0001), 5.960_464_5e-8);
        assert_eq!(f16_to_f32(0x7bff), 65504.0);
        assert!(f16_to_f32(0x7c00).is_infinite());
    }
}
