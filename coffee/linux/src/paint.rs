//! Draws a frame: Coffee's table of shapes, words and pictures, handed to Coffee's own shaders.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use coffee::Rect;
use glow::{
    Context, HasContext, NativeProgram, NativeTexture, NativeUniformLocation, NativeVertexArray,
};

use crate::failure::Outcome;
use crate::letters::Letters;
use crate::pictures::Pictures;
use crate::texture::{Kind, Texture};

const VERTEX: &str = include_str!(concat!(env!("OUT_DIR"), "/scene.vert"));
const FRAGMENT: &str = include_str!(concat!(env!("OUT_DIR"), "/scene.frag"));

/// How many numbers say what one thing is, and how many pixels of four they make in the table.
const RECORD: usize = 112;
const COLUMNS: u32 = (RECORD / 4) as u32;

/// The kinds of thing in the table that this has to look at.
const WORDS: f32 = 3.0;
const PICTURE: f32 = 4.0;
const SHAPE: f32 = 5.0;
/// What is behind, blurred. All that is behind is other windows, which only the compositor can see.
const BEHIND: f32 = 6.0;

pub struct Painter {
    gl: Rc<Context>,
    program: NativeProgram,
    empty: NativeVertexArray,
    first: Option<NativeUniformLocation>,
    viewport: Option<NativeUniformLocation>,
    origin: Option<NativeUniformLocation>,
    scale: Option<NativeUniformLocation>,
    table: Texture,
    records: Vec<f32>,
    /// The frame's rows, and how many pixels one of its points is.
    rows: Vec<Row>,
    scale_is: f32,
}

/// A row of the table, as far as drawing it goes.
struct Row {
    needs: Needs,
    /// Nothing of it is outside this: left, top, right and bottom.
    clip: [f32; 4],
    version: u64,
}

/// A frame's rows in one part of the canvas.
pub struct Part {
    at: Rect,
    needs: Vec<Needs>,
    pub version: u64,
}

/// What a row of the table needs bound to be drawn.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Nothing,
    Picture(NativeTexture),
    /// It is left out.
    Skip,
}

impl Painter {
    pub fn new(gl: Rc<Context>) -> Outcome<Self> {
        let program = program(&gl)?;
        let table = Texture::new(&gl, Kind::Table, (COLUMNS, 64))?;
        // SAFETY: the context is current on this thread, the only one there is.
        unsafe {
            gl.use_program(Some(program));
            let at = |name| gl.get_uniform_location(program, name);
            gl.uniform_1_i32(at("records").as_ref(), 0);
            gl.uniform_1_i32(at("picture").as_ref(), 1);
            let empty = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(empty));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            Ok(Self {
                first: at("first"),
                viewport: at("viewport"),
                origin: at("origin"),
                scale: at("scale"),
                program,
                empty,
                table,
                records: Vec::new(),
                rows: Vec::new(),
                scale_is: 1.0,
                gl,
            })
        }
    }

    pub fn gl(&self) -> &Rc<Context> {
        &self.gl
    }

    /// Take a frame's table, to draw parts of.
    pub fn take(&mut self, records: &[f32], scale: f32, letters: &Letters, pictures: &Pictures) {
        self.scale_is = scale;
        let mut table = std::mem::take(&mut self.records);
        table.clear();
        table.extend_from_slice(records);
        let (rows, _) = table.as_chunks_mut::<RECORD>();
        self.rows = (rows.iter_mut())
            .map(|row| {
                let needs = settle(row, letters, pictures);
                let mut hasher = DefaultHasher::new();
                row.map(f32::to_bits).hash(&mut hasher);
                if let Some(picture) = pictures.get(row[1] as u32).filter(|_| row[0] != WORDS) {
                    picture.version.hash(&mut hasher);
                }
                Row {
                    needs,
                    clip: [row[24], row[25], row[24] + row[26], row[25] + row[27]],
                    version: hasher.finish(),
                }
            })
            .collect();
        if let Err(error) = self.hand_over(&table) {
            eprintln!("breve: a frame was not drawn: {error}");
            self.rows.clear();
        }
        self.records = table;
    }

    fn hand_over(&mut self, table: &[f32]) -> Outcome<()> {
        let rows = (table.len() / RECORD) as u32;
        if rows == 0 {
            return Ok(());
        }
        if rows > self.table.size.1 {
            let size = (COLUMNS, rows.next_power_of_two());
            self.table = Texture::new(&self.gl, Kind::Table, size)?;
        }
        // SAFETY: any `f32` is four plain bytes, and the slice is as long as the numbers are.
        let bytes = unsafe {
            std::slice::from_raw_parts(table.as_ptr().cast::<u8>(), std::mem::size_of_val(table))
        };
        self.table.write((0, 0), (COLUMNS, rows), bytes);
        Ok(())
    }

    /// What of the frame is in this part of the canvas: each row's need, and a number that differs if any of it does.
    pub fn part(&self, part: Rect) -> Part {
        let mut hasher = DefaultHasher::new();
        let needs = (self.rows.iter())
            .map(|row| {
                let [left, top, right, bottom] = row.clip;
                let meets = left < part.x + part.w
                    && right > part.x
                    && top < part.y + part.h
                    && bottom > part.y;
                if !meets || row.needs == Needs::Skip {
                    return Needs::Skip;
                }
                row.version.hash(&mut hasher);
                row.needs
            })
            .collect();
        Part {
            at: part,
            needs,
            version: hasher.finish(),
        }
    }

    /// Draw a part over the whole of the window that is current, `size` pixels large, in as few calls as the order allows:
    /// a row joins those before it unless it needs another picture.
    pub fn draw(&self, part: &Part, size: (u32, u32)) {
        // SAFETY: as in `new`.
        unsafe {
            self.gl.viewport(0, 0, size.0 as i32, size.1 as i32);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            let viewport = self.viewport.as_ref();
            self.gl
                .uniform_2_f32(viewport, size.0 as f32, size.1 as f32);
            let (x, y) = (part.at.x * self.scale_is, part.at.y * self.scale_is);
            self.gl.uniform_2_f32(self.origin.as_ref(), x, y);
            self.gl.uniform_1_f32(self.scale.as_ref(), self.scale_is);
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.table.id));
            self.gl.active_texture(crate::texture::PICTURES);
        }
        let mut start = 0;
        let mut picture = None;
        for (row, need) in part.needs.iter().enumerate() {
            match *need {
                Needs::Nothing => {}
                Needs::Picture(next) => {
                    if picture.is_some_and(|bound| bound != next) {
                        self.rows(start..row, picture);
                        start = row;
                    }
                    picture = Some(next);
                }
                Needs::Skip => {
                    self.rows(start..row, picture);
                    (start, picture) = (row + 1, None);
                }
            }
        }
        self.rows(start..part.needs.len(), picture);
    }

    fn rows(&self, rows: Range<usize>, picture: Option<NativeTexture>) {
        if rows.is_empty() {
            return;
        }
        // SAFETY: as in `new`. A table bound where no picture is needed is never read.
        unsafe {
            let bound = picture.unwrap_or(self.table.id);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(bound));
            self.gl
                .uniform_1_i32(self.first.as_ref(), rows.start as i32);
            self.gl
                .draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, rows.len() as i32);
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe {
            self.gl.delete_program(self.program);
            self.gl.delete_vertex_array(self.empty);
        }
    }
}

/// Fill in where a line of words goes and lies, which Coffee leaves to whoever drew it.
fn settle(row: &mut [f32; RECORD], letters: &Letters, pictures: &Pictures) -> Needs {
    let id = row[1] as u32;
    match row[0] {
        WORDS => {
            let Some(line) = letters.get(id) else {
                return Needs::Skip;
            };
            row[4] += line.offset.0;
            row[5] += line.offset.1;
            (row[6], row[7]) = line.covers;
            row[16..20].copy_from_slice(
                &[line.at.0, line.at.1, line.size.0, line.size.1].map(|texels| texels as f32),
            );
            Needs::Picture(line.texture)
        }
        PICTURE | SHAPE => (pictures.get(id)).map_or(Needs::Skip, |kept| Needs::Picture(kept.id)),
        BEHIND => Needs::Skip,
        _ => Needs::Nothing,
    }
}

fn program(gl: &Context) -> Outcome<NativeProgram> {
    // SAFETY: as in `Painter::new`.
    unsafe {
        let program = gl.create_program()?;
        for (stage, source) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, FRAGMENT),
        ] {
            let shader = gl.create_shader(stage)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(format!("a shader: {}", gl.get_shader_info_log(shader)).into());
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        match gl.get_program_link_status(program) {
            true => Ok(program),
            false => Err(format!("the shaders: {}", gl.get_program_info_log(program)).into()),
        }
    }
}
