//! Reads the part of a binary glTF (`.glb`) a turntable needs: every triangle in the default
//! scene, placed by its nodes, with its normals, its vertex colours as baked occlusion, and its
//! material's base colour, metallic and roughness factors. Textures are ignored.

use super::document::{Accessor, Document, Primitive};
use super::vector::{Affine, Vec3, vec3};

const MAGIC: u32 = 0x4654_6C67;
const JSON: u32 = 0x4E4F_534A;
const BIN: u32 = 0x004E_4942;
const TRIANGLES: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Linear RGB.
    pub colour: Vec3,
    pub metallic: f32,
    pub roughness: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    /// 1 in the open, toward 0 in a crease.
    pub occlusion: f32,
}

/// Every triangle of a model, in its own units.
#[derive(Debug, Default)]
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's material, an index into `materials`.
    pub material_of: Vec<u16>,
    pub materials: Vec<Material>,
}

impl Model {
    pub fn parse(glb: &[u8]) -> Result<Model, String> {
        let (json, bin) = chunks(glb)?;
        let document: Document = serde_json::from_slice(json).map_err(|err| err.to_string())?;
        let reader = Reader {
            document: &document,
            bin,
        };
        let mut model = Model {
            materials: document
                .materials
                .iter()
                .map(|material| {
                    let [r, g, b, _] = material.pbr.colour;
                    Material {
                        colour: vec3(r, g, b),
                        metallic: material.pbr.metallic.clamp(0.0, 1.0),
                        roughness: material.pbr.roughness.clamp(0.0, 1.0),
                    }
                })
                .collect(),
            ..Model::default()
        };
        let roots = match document.scenes.get(document.scene) {
            Some(scene) => scene.nodes.clone(),
            None => (0..document.nodes.len()).collect(),
        };
        for root in roots {
            reader.node(root, Affine::IDENTITY, &mut model, 0)?;
        }
        if model.triangles.is_empty() {
            return Err("no triangles".to_owned());
        }
        Ok(model)
    }
}

fn chunks(glb: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let word = |at: usize| -> Result<u32, String> {
        let bytes = glb.get(at..at + 4).ok_or("the file ends early")?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    if word(0)? != MAGIC || word(4)? != 2 {
        return Err("not a glTF 2.0 binary".to_owned());
    }
    let (mut at, mut json, mut bin) = (12, None, None);
    while at + 8 <= glb.len() {
        let (length, kind) = (word(at)? as usize, word(at + 4)?);
        let body = glb
            .get(at + 8..at + 8 + length)
            .ok_or("a chunk runs past the end")?;
        match kind {
            JSON => json = Some(body),
            BIN => bin = Some(body),
            _ => {}
        }
        at += 8 + length;
    }
    Ok((json.ok_or("no JSON chunk")?, bin.unwrap_or(&[])))
}

struct Reader<'a> {
    document: &'a Document,
    bin: &'a [u8],
}

/// Deeper than any real model's nodes: a cycle in a broken file stops here.
const DEPTH: usize = 64;

impl Reader<'_> {
    fn node(
        &self,
        index: usize,
        parent: Affine,
        model: &mut Model,
        depth: usize,
    ) -> Result<(), String> {
        let node = self
            .document
            .nodes
            .get(index)
            .ok_or("a node that isn't there")?;
        if depth > DEPTH {
            return Err("nodes nest too deep".to_owned());
        }
        let local = match node.matrix {
            Some(matrix) => Affine(matrix),
            None => Affine::from_parts(
                node.translation.unwrap_or([0.0; 3]),
                node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]),
                node.scale.unwrap_or([1.0; 3]),
            ),
        };
        let transform = parent.then(local);
        if let Some(mesh) = node.mesh {
            let mesh = self
                .document
                .meshes
                .get(mesh)
                .ok_or("a mesh that isn't there")?;
            for primitive in &mesh.primitives {
                self.primitive(primitive, &transform, model)?;
            }
        }
        for &child in &node.children {
            self.node(child, transform, model, depth + 1)?;
        }
        Ok(())
    }

    fn primitive(
        &self,
        primitive: &Primitive,
        transform: &Affine,
        model: &mut Model,
    ) -> Result<(), String> {
        if primitive.mode.unwrap_or(TRIANGLES) != TRIANGLES {
            return Ok(());
        }
        let positions = self.floats(primitive.attributes.position, 3)?;
        let count = positions.len() / 3;
        let indices: Vec<u32> = match primitive.indices {
            Some(accessor) => self.indices(accessor)?,
            None => (0..count as u32).collect(),
        };
        if indices.iter().any(|&index| index as usize >= count) {
            return Err("an index past the vertices".to_owned());
        }
        let normals = primitive
            .attributes
            .normal
            .map(|a| self.floats(a, 3))
            .transpose()?;
        let colours = primitive
            .attributes
            .colour
            .map(|a| self.colours(a))
            .transpose()?;
        if normals
            .as_ref()
            .is_some_and(|normals| normals.len() != count * 3)
            || colours
                .as_ref()
                .is_some_and(|colours| colours.len() != count)
        {
            return Err("normals or colours that don't match the positions".to_owned());
        }
        let base = model.vertices.len() as u32;
        let at =
            |values: &[f32], i: usize| vec3(values[i * 3], values[i * 3 + 1], values[i * 3 + 2]);
        for i in 0..count {
            model.vertices.push(Vertex {
                position: transform.point(at(&positions, i)),
                normal: normals
                    .as_ref()
                    .map_or(Vec3::ZERO, |normals| transform.normal(at(normals, i))),
                occlusion: colours.as_ref().map_or(1.0, |colours| colours[i]),
            });
        }
        let material = match primitive.material {
            Some(index) if index < model.materials.len() => index,
            _ => {
                model.materials.push(Material {
                    colour: Vec3::splat(1.0),
                    metallic: 1.0,
                    roughness: 1.0,
                });
                model.materials.len() - 1
            }
        };
        let material = u16::try_from(material).map_err(|_| "too many materials")?;
        let first = model.triangles.len();
        for corners in indices.as_chunks::<3>().0 {
            model
                .triangles
                .push([base + corners[0], base + corners[1], base + corners[2]]);
            model.material_of.push(material);
        }
        if normals.is_none() {
            smooth_normals(model, first);
        }
        Ok(())
    }

    /// The accessor's bytes, each element's start and its size in bytes.
    fn elements(&self, index: usize, width: usize) -> Result<(&Accessor, Vec<&[u8]>), String> {
        let accessor = self
            .document
            .accessors
            .get(index)
            .ok_or("an accessor that isn't there")?;
        let view = accessor
            .view
            .and_then(|view| self.document.views.get(view))
            .ok_or("an accessor without a buffer view")?;
        let size = component_size(accessor.component)? * width;
        let stride = view.stride.unwrap_or(size);
        let body = self
            .bin
            .get(view.offset..view.offset + view.length)
            .ok_or("a buffer view past the data")?;
        let elements = (0..accessor.count)
            .map(|i| {
                let start = accessor.offset + i * stride;
                body.get(start..start + size)
                    .ok_or("an accessor past its view")
            })
            .collect::<Result<_, _>>()?;
        Ok((accessor, elements))
    }

    fn floats(&self, index: usize, width: usize) -> Result<Vec<f32>, String> {
        let (accessor, elements) = self.elements(index, width)?;
        if accessor.component != 5126 {
            return Err("positions and normals must be floats".to_owned());
        }
        Ok(elements
            .iter()
            .flat_map(|bytes| {
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&b| f32::from_le_bytes(b))
            })
            .collect())
    }

    fn indices(&self, index: usize) -> Result<Vec<u32>, String> {
        let (accessor, elements) = self.elements(index, 1)?;
        elements
            .iter()
            .map(|bytes| match accessor.component {
                5121 => Ok(u32::from(bytes[0])),
                5123 => Ok(u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))),
                5125 => Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                _ => Err("indices must be unsigned integers".to_owned()),
            })
            .collect()
    }

    /// Each vertex colour's mean of red, green and blue: the baked occlusion is grey.
    fn colours(&self, index: usize) -> Result<Vec<f32>, String> {
        let accessor = self
            .document
            .accessors
            .get(index)
            .ok_or("an accessor that isn't there")?;
        let width = match accessor.kind.as_str() {
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return Err("vertex colours must be VEC3 or VEC4".to_owned()),
        };
        let (accessor, elements) = self.elements(index, width)?;
        let channel = |bytes: &[u8]| -> f32 {
            match accessor.component {
                5126 => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
                5121 if accessor.normalized => f32::from(bytes[0]) / 255.0,
                5123 if accessor.normalized => {
                    f32::from(u16::from_le_bytes([bytes[0], bytes[1]])) / 65535.0
                }
                _ => 1.0,
            }
        };
        let size = component_size(accessor.component)?;
        Ok(elements
            .iter()
            .map(|bytes| (0..3).map(|c| channel(&bytes[c * size..])).sum::<f32>() / 3.0)
            .collect())
    }
}

fn component_size(component: u32) -> Result<usize, String> {
    match component {
        5120 | 5121 => Ok(1),
        5122 | 5123 => Ok(2),
        5125 | 5126 => Ok(4),
        _ => Err(format!("component type {component}")),
    }
}

/// Normals for triangles from `first` on, from the faces around each vertex.
fn smooth_normals(model: &mut Model, first: usize) {
    for &[a, b, c] in &model.triangles[first..] {
        let [pa, pb, pc] = [a, b, c].map(|i| model.vertices[i as usize].position);
        let face = (pb - pa).cross(pc - pa);
        for i in [a, b, c] {
            let vertex = &mut model.vertices[i as usize];
            vertex.normal = vertex.normal + face;
        }
    }
    for &[a, b, c] in &model.triangles[first..] {
        for i in [a, b, c] {
            let vertex = &mut model.vertices[i as usize];
            vertex.normal = vertex.normal.normalized();
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    //! A glb written by hand, for tests.

    /// One triangle per (corners, material colour), the second node moved up by `lift`.
    pub fn glb(triangles: &[([[f32; 3]; 3], [f32; 3])], lift: f32) -> Vec<u8> {
        let mut bin = Vec::new();
        let mut accessors = Vec::new();
        let mut views = Vec::new();
        let mut meshes = Vec::new();
        let mut nodes = Vec::new();
        let mut materials = Vec::new();
        for (index, (corners, colour)) in triangles.iter().enumerate() {
            let start = bin.len();
            for corner in corners {
                for value in corner {
                    bin.extend_from_slice(&value.to_le_bytes());
                }
            }
            views.push(serde_json::json!({ "buffer": 0, "byteOffset": start, "byteLength": 36 }));
            accessors.push(serde_json::json!({
                "bufferView": index, "componentType": 5126, "count": 3, "type": "VEC3"
            }));
            meshes.push(serde_json::json!({
                "primitives": [{ "attributes": { "POSITION": index }, "material": index }]
            }));
            materials.push(serde_json::json!({
                "pbrMetallicRoughness": {
                    "baseColorFactor": [colour[0], colour[1], colour[2], 1.0],
                    "metallicFactor": 0.0, "roughnessFactor": 0.4
                }
            }));
            let translation = if index == 1 {
                [0.0, 0.0, lift]
            } else {
                [0.0; 3]
            };
            nodes.push(serde_json::json!({ "mesh": index, "translation": translation }));
        }
        let json = serde_json::json!({
            "asset": { "version": "2.0" },
            "scenes": [{ "nodes": (0..triangles.len()).collect::<Vec<_>>() }],
            "nodes": nodes, "meshes": meshes, "materials": materials,
            "accessors": accessors, "bufferViews": views,
            "buffers": [{ "byteLength": bin.len() }],
        });
        let mut json = serde_json::to_vec(&json).unwrap_or_default();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut glb = Vec::new();
        let total = 12 + 8 + json.len() + 8 + bin.len();
        for word in [
            super::MAGIC,
            2,
            total as u32,
            json.len() as u32,
            super::JSON,
        ] {
            glb.extend_from_slice(&word.to_le_bytes());
        }
        glb.extend_from_slice(&json);
        for word in [bin.len() as u32, super::BIN] {
            glb.extend_from_slice(&word.to_le_bytes());
        }
        glb.extend_from_slice(&bin);
        glb
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::glb;
    use super::*;

    #[test]
    fn triangles_placed_by_their_nodes_with_their_materials() {
        let flat = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let file = glb(&[(flat, [1.0, 0.0, 0.0]), (flat, [0.0, 0.0, 1.0])], 2.0);
        let model = Model::parse(&file).expect("parses");
        assert_eq!(model.triangles, vec![[0, 1, 2], [3, 4, 5]]);
        assert_eq!(model.vertices[4].position, vec3(1.0, 0.0, 2.0));
        assert_eq!(
            model.materials[usize::from(model.material_of[1])].colour,
            vec3(0.0, 0.0, 1.0)
        );
        assert_eq!(
            model.vertices[0].normal,
            vec3(0.0, 0.0, 1.0),
            "normals from the faces"
        );
        assert_eq!(model.vertices[0].occlusion, 1.0, "no colours, no occlusion");
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(Model::parse(b"not a model").is_err());
        let mut file = glb(&[([[0.0; 3]; 3], [1.0; 3])], 0.0);
        file.truncate(file.len() - 10);
        assert!(Model::parse(&file).is_err());
    }
}
