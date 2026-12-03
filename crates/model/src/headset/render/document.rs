//! The glTF JSON a turntable reads: the scene graph, meshes, materials and accessors, with
//! glTF's defaults. Everything else in the file is ignored.

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Document {
    #[serde(default)]
    pub(super) scene: usize,
    #[serde(default)]
    pub(super) scenes: Vec<Scene>,
    #[serde(default)]
    pub(super) nodes: Vec<Node>,
    #[serde(default)]
    pub(super) meshes: Vec<Mesh>,
    #[serde(default)]
    pub(super) materials: Vec<DocMaterial>,
    #[serde(default)]
    pub(super) accessors: Vec<Accessor>,
    #[serde(default, rename = "bufferViews")]
    pub(super) views: Vec<View>,
}

#[derive(Deserialize)]
pub(super) struct Scene {
    #[serde(default)]
    pub(super) nodes: Vec<usize>,
}

#[derive(Deserialize)]
pub(super) struct Node {
    pub(super) mesh: Option<usize>,
    #[serde(default)]
    pub(super) children: Vec<usize>,
    pub(super) matrix: Option<[f32; 16]>,
    pub(super) translation: Option<[f32; 3]>,
    pub(super) rotation: Option<[f32; 4]>,
    pub(super) scale: Option<[f32; 3]>,
}

#[derive(Deserialize)]
pub(super) struct Mesh {
    pub(super) primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
pub(super) struct Primitive {
    pub(super) attributes: Attributes,
    pub(super) indices: Option<usize>,
    pub(super) material: Option<usize>,
    pub(super) mode: Option<u32>,
}

#[derive(Deserialize)]
pub(super) struct Attributes {
    #[serde(rename = "POSITION")]
    pub(super) position: usize,
    #[serde(rename = "NORMAL")]
    pub(super) normal: Option<usize>,
    #[serde(rename = "COLOR_0")]
    pub(super) colour: Option<usize>,
}

#[derive(Deserialize, Default)]
pub(super) struct DocMaterial {
    #[serde(default, rename = "pbrMetallicRoughness")]
    pub(super) pbr: Pbr,
}

#[derive(Deserialize)]
pub(super) struct Pbr {
    #[serde(default = "white", rename = "baseColorFactor")]
    pub(super) colour: [f32; 4],
    #[serde(default = "one", rename = "metallicFactor")]
    pub(super) metallic: f32,
    #[serde(default = "one", rename = "roughnessFactor")]
    pub(super) roughness: f32,
}

impl Default for Pbr {
    fn default() -> Pbr {
        Pbr {
            colour: white(),
            metallic: one(),
            roughness: one(),
        }
    }
}

fn white() -> [f32; 4] {
    [1.0; 4]
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
pub(super) struct Accessor {
    #[serde(rename = "bufferView")]
    pub(super) view: Option<usize>,
    #[serde(default, rename = "byteOffset")]
    pub(super) offset: usize,
    #[serde(rename = "componentType")]
    pub(super) component: u32,
    pub(super) count: usize,
    #[serde(rename = "type")]
    pub(super) kind: String,
    #[serde(default)]
    pub(super) normalized: bool,
}

#[derive(Deserialize)]
pub(super) struct View {
    #[serde(default, rename = "byteOffset")]
    pub(super) offset: usize,
    #[serde(rename = "byteLength")]
    pub(super) length: usize,
    #[serde(rename = "byteStride")]
    pub(super) stride: Option<usize>,
}
