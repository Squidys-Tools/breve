//! A headset's turntable drawn from its model (a `model.glb`, made by `cargo devices`): the
//! frames [`spin`](super::spin) plays, rendered on the CPU at the card's real size in the studio
//! Cycles renders in (`devices/studio.py`), so it is drawn once per headset and shape, not live.

mod document;
pub mod glb;
mod shade;
mod vector;

use std::ops::Range;

use rayon::prelude::*;

pub use glb::Model;
use glb::{Material, Vertex};
use shade::LIGHTS;
use vector::{Vec3, vec3};

use super::spin::turn;

/// studio.py's camera: where the turn starts, how far it looks down, its lens, and how much of
/// the frame the model's bounding sphere fills.
const HERO: f32 = 25.0;
const ELEVATION: f32 = 18.0;
const LENS: f32 = 85.0;
const FILL: f32 = 0.92;
/// Samples per pixel along each side, for smooth edges.
const SUPERSAMPLE: u32 = 3;
const SAMPLES: usize = (SUPERSAMPLE * SUPERSAMPLE) as usize;
const SHADOW: u32 = 256;
/// How far the shadow maps reach from the centre: the model fills a unit sphere.
const REACH: f32 = 1.05;

pub struct Turntable {
    vertices: Vec<Vertex>,
    triangles: Vec<[u32; 3]>,
    material_of: Vec<u16>,
    materials: Vec<Material>,
}

/// One frame, `size` px square, straight (not premultiplied) RGBA.
pub type Rgba = Vec<u8>;

impl Turntable {
    /// The model centred on its bounding box and scaled so its farthest point is 1 away, as
    /// studio.py frames it.
    pub fn new(model: Model) -> Turntable {
        let Model {
            mut vertices,
            triangles,
            material_of,
            materials,
        } = model;
        let (low, high) = vertices.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(low, high), v| (low.min(v.position), high.max(v.position)),
        );
        let centre = (low + high) * 0.5;
        let radius = vertices
            .iter()
            .map(|v| (v.position - centre).length())
            .fold(f32::EPSILON, f32::max);
        for vertex in &mut vertices {
            vertex.position = (vertex.position - centre) * (1.0 / radius);
        }
        Turntable {
            vertices,
            triangles,
            material_of,
            materials,
        }
    }

    /// The spin's frames `range` (of [`FRAMES`](super::spin::FRAMES), from the hero view), rendered in parallel.
    pub fn frames(&self, range: Range<usize>, size: u32) -> Vec<Rgba> {
        range
            .into_par_iter()
            .map(|index| self.frame(turn(index), size))
            .collect()
    }

    /// The model turned `turn` degrees past the hero view.
    pub fn frame(&self, turn: f32, size: u32) -> Rgba {
        let angle = (HERO + turn).to_radians();
        let posed: Vec<Vertex> = self
            .vertices
            .iter()
            .map(|v| Vertex {
                position: v.position.turned(angle),
                normal: v.normal.turned(angle),
                occlusion: v.occlusion,
            })
            .collect();
        let shadows: Vec<ShadowMap> = LIGHTS
            .iter()
            .map(|light| ShadowMap::new(light.position, &posed, &self.triangles))
            .collect();

        let camera = Camera::new();
        let wide = size * SUPERSAMPLE;
        let screen: Vec<[f32; 4]> = posed
            .iter()
            .map(|v| camera.project(v.position, wide))
            .collect();
        let mut target = Target::new(wide, wide, true);
        target.raster(&screen, &self.triangles);

        let mut out = vec![0u8; (size * size * 4) as usize];
        for (pixel, rgba) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (px, py) = (pixel as u32 % size, pixel as u32 / size);
            let (mut sum, mut covered) = (Vec3::ZERO, 0u32);
            // Each triangle in the pixel is shaded once, at its first sample: the samples
            // find its edges, and light changes little across a pixel.
            let mut shaded: [(u32, Vec3); SAMPLES] = [(u32::MAX, Vec3::ZERO); SAMPLES];
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let index = ((py * SUPERSAMPLE + sy) * wide + px * SUPERSAMPLE + sx) as usize;
                    let Some(hit) = target.hits[index] else {
                        continue;
                    };
                    let colour = match shaded.iter().find(|(seen, _)| *seen == hit.triangle) {
                        Some(&(_, colour)) => colour,
                        None => {
                            let colour = self.shade(&posed, hit, &camera, &shadows);
                            shaded[covered as usize] = (hit.triangle, colour);
                            colour
                        }
                    };
                    sum = sum + colour;
                    covered += 1;
                }
            }
            if covered > 0 {
                let colour = sum * (1.0 / covered as f32);
                let alpha = covered as f32 / SAMPLES as f32;
                rgba.copy_from_slice(&[
                    byte(colour.x),
                    byte(colour.y),
                    byte(colour.z),
                    byte(alpha),
                ]);
            }
        }
        out
    }

    /// The display colour where `hit` lands.
    fn shade(&self, posed: &[Vertex], hit: Hit, camera: &Camera, shadows: &[ShadowMap]) -> Vec3 {
        let corners = self.triangles[hit.triangle as usize].map(|i| &posed[i as usize]);
        let [b0, b1, b2] = hit.weights;
        let blend =
            |f: fn(&Vertex) -> Vec3| f(corners[0]) * b0 + f(corners[1]) * b1 + f(corners[2]) * b2;
        let point = blend(|v| v.position);
        let view = (camera.eye - point).normalized();
        let mut normal = blend(|v| v.normal).normalized();
        if normal == Vec3::ZERO {
            normal = view;
        }
        // Thin parts are seen from both sides.
        if normal.dot(view) < 0.0 {
            normal = -normal;
        }
        let occlusion =
            corners[0].occlusion * b0 + corners[1].occlusion * b1 + corners[2].occlusion * b2;
        let mut lit = [0.0; LIGHTS.len()];
        for (lit, map) in lit.iter_mut().zip(shadows) {
            *lit = map.lit(point + normal * 0.01);
        }
        let material = &self.materials[usize::from(self.material_of[hit.triangle as usize])];
        shade::agx(shade::radiance(
            point, normal, view, material, occlusion, &lit,
        ))
    }
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

struct Camera {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    /// 1 / tan(half the field of view), for a 36 mm sensor.
    focal: f32,
}

impl Camera {
    fn new() -> Camera {
        let focal = LENS / 18.0;
        let distance = 1.0 / (FILL * (1.0 / focal).atan().sin());
        let pitch = ELEVATION.to_radians();
        let eye = vec3(0.0, -distance * pitch.cos(), distance * pitch.sin());
        let forward = (-eye).normalized();
        let right = forward.cross(vec3(0.0, 0.0, 1.0)).normalized();
        let up = right.cross(forward);
        Camera {
            eye,
            forward,
            right,
            up,
            focal,
        }
    }

    /// Pixel x, y, depth and 1/depth, in a `size` px square.
    fn project(&self, point: Vec3, size: u32) -> [f32; 4] {
        let relative = point - self.eye;
        let depth = relative.dot(self.forward);
        let x = relative.dot(self.right) * self.focal / depth;
        let y = relative.dot(self.up) * self.focal / depth;
        let size = size as f32;
        [
            (x * 0.5 + 0.5) * size,
            (0.5 - y * 0.5) * size,
            depth,
            1.0 / depth,
        ]
    }
}

#[derive(Clone, Copy)]
struct Hit {
    triangle: u32,
    /// Perspective-correct barycentric weights of its corners.
    weights: [f32; 3],
}

struct Target {
    width: u32,
    height: u32,
    depth: Vec<f32>,
    /// Empty when the target keeps only depth, as a shadow map does.
    hits: Vec<Option<Hit>>,
}

impl Target {
    fn new(width: u32, height: u32, record: bool) -> Target {
        let count = (width * height) as usize;
        Target {
            width,
            height,
            depth: vec![f32::INFINITY; count],
            hits: if record {
                vec![None; count]
            } else {
                Vec::new()
            },
        }
    }

    /// Draws the nearest of `triangles` at each pixel centre; `screen` is each vertex's pixel
    /// x, y, depth and 1/w. A target with hits keeps which triangle and where.
    fn raster(&mut self, screen: &[[f32; 4]], triangles: &[[u32; 3]]) {
        for (index, &[a, b, c]) in triangles.iter().enumerate() {
            let [p0, p1, p2] = [a, b, c].map(|i| screen[i as usize]);
            let area = edge(p0, p1, p2[0], p2[1]);
            if area.abs() < 1e-9 || p0[2] <= 0.0 || p1[2] <= 0.0 || p2[2] <= 0.0 {
                continue;
            }
            let clamp = |value: f32, top: u32| (value.max(0.0) as u32).min(top);
            let x0 = clamp(p0[0].min(p1[0]).min(p2[0]).floor(), self.width);
            let x1 = clamp(p0[0].max(p1[0]).max(p2[0]).ceil(), self.width);
            let y0 = clamp(p0[1].min(p1[1]).min(p2[1]).floor(), self.height);
            let y1 = clamp(p0[1].max(p1[1]).max(p2[1]).ceil(), self.height);
            let inverse = 1.0 / area;
            for y in y0..y1 {
                for x in x0..x1 {
                    let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = edge(p1, p2, sx, sy) * inverse;
                    let w1 = edge(p2, p0, sx, sy) * inverse;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let at = (y * self.width + x) as usize;
                    if self.hits.is_empty() {
                        // Depth alone, seen straight on: no perspective to correct.
                        let depth = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                        self.depth[at] = self.depth[at].min(depth);
                        continue;
                    }
                    let (q0, q1, q2) = (w0 * p0[3], w1 * p1[3], w2 * p2[3]);
                    let sum = q0 + q1 + q2;
                    let weights = [q0 / sum, q1 / sum, q2 / sum];
                    let depth = weights[0] * p0[2] + weights[1] * p1[2] + weights[2] * p2[2];
                    if depth < self.depth[at] {
                        self.depth[at] = depth;
                        if let Some(hit) = self.hits.get_mut(at) {
                            *hit = Some(Hit {
                                triangle: index as u32,
                                weights,
                            });
                        }
                    }
                }
            }
        }
    }
}

/// Twice the signed area of the triangle `a`, `b`, (`x`, `y`).
fn edge(a: [f32; 4], b: [f32; 4], x: f32, y: f32) -> f32 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}

/// What one light sees of the posed model, looking straight at its centre.
struct ShadowMap {
    toward: Vec3,
    across: Vec3,
    up: Vec3,
    target: Target,
    /// Texels between the samples that soften the edge: wider for a bigger light.
    spread: f32,
}

impl ShadowMap {
    fn new(light: Vec3, posed: &[Vertex], triangles: &[[u32; 3]]) -> ShadowMap {
        let toward = light.normalized();
        let helper = if toward.z.abs() > 0.9 {
            vec3(1.0, 0.0, 0.0)
        } else {
            vec3(0.0, 0.0, 1.0)
        };
        let across = toward.cross(helper).normalized();
        let up = across.cross(toward);
        let mut map = ShadowMap {
            toward,
            across,
            up,
            target: Target::new(SHADOW, SHADOW, false),
            spread: 0.0,
        };
        let radius = LIGHTS
            .iter()
            .find(|l| l.position == light)
            .map_or(1.0, |l| l.radius / l.position.length());
        // About how far a penumbra spreads over the model's own depth, in texels.
        map.spread = (radius * 0.12 * SHADOW as f32 / (2.0 * REACH) / 2.0).max(0.75);
        let screen: Vec<[f32; 4]> = posed.iter().map(|v| map.project(v.position)).collect();
        map.target.raster(&screen, triangles);
        map
    }

    fn project(&self, point: Vec3) -> [f32; 4] {
        let size = SHADOW as f32;
        [
            (point.dot(self.across) / REACH * 0.5 + 0.5) * size,
            (point.dot(self.up) / REACH * 0.5 + 0.5) * size,
            REACH * 2.0 - point.dot(self.toward),
            1.0,
        ]
    }

    /// How much of the light reaches `point`, 0 to 1, softened over a 5×5 patch.
    fn lit(&self, point: Vec3) -> f32 {
        let [x, y, depth, _] = self.project(point);
        let bias = 0.012;
        let mut lit = 0;
        for dy in -2..=2 {
            for dx in -2..=2 {
                let sx = (x + dx as f32 * self.spread) as i64;
                let sy = (y + dy as f32 * self.spread) as i64;
                let inside =
                    (0..i64::from(SHADOW)).contains(&sx) && (0..i64::from(SHADOW)).contains(&sy);
                let nearest = if inside {
                    self.target.depth[(sy * i64::from(SHADOW) + sx) as usize]
                } else {
                    f32::INFINITY
                };
                if depth - bias <= nearest {
                    lit += 1;
                }
            }
        }
        lit as f32 / 25.0
    }
}

#[cfg(test)]
mod tests {
    use super::glb::test_support::glb;
    use super::*;

    /// A square facing the camera at the hero turn.
    fn squares() -> Turntable {
        let quad = |y: f32| {
            [
                [[-1.0, y, -1.0], [1.0, y, -1.0], [1.0, y, 1.0]],
                [[-1.0, y, -1.0], [1.0, y, 1.0], [-1.0, y, 1.0]],
            ]
        };
        let [front_a, front_b] = quad(0.0);
        let file = glb(&[(front_a, [0.8; 3]), (front_b, [0.8; 3])], 0.0);
        Turntable::new(Model::parse(&file).expect("parses"))
    }

    fn pixel(frame: &Rgba, size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        [frame[at], frame[at + 1], frame[at + 2], frame[at + 3]]
    }

    #[test]
    fn the_model_fills_the_middle_and_leaves_the_corners_clear() {
        let frame = squares().frame(-HERO, 64);
        assert_eq!(frame.len(), 64 * 64 * 4);
        assert_eq!(pixel(&frame, 64, 32, 32)[3], 255, "solid in the middle");
        assert_eq!(pixel(&frame, 64, 0, 0)[3], 0, "clear in the corner");
        assert!(pixel(&frame, 64, 32, 32)[0] > 40, "lit, not black");
    }

    #[test]
    fn edges_are_smooth_and_a_turn_changes_the_picture() {
        let turntable = squares();
        let frame = turntable.frame(-HERO, 64);
        let partial = frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0 && p[3] < 255)
            .count();
        assert!(partial > 10, "edge pixels are partly covered: {partial}");
        let edge_on = turntable.frame(90.0 - HERO, 64);
        let solid = |frame: &Rgba| {
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 255)
                .count()
        };
        assert!(
            solid(&edge_on) * 10 < solid(&frame),
            "a square seen edge-on almost vanishes"
        );
    }

    #[test]
    fn a_part_in_front_casts_a_shadow() {
        // A small square between the key light and a big one darkens it.
        let key = LIGHTS[0].position.normalized();
        let big = [[-1.0, 0.3, -1.0], [1.0, 0.3, -1.0], [0.0, 0.3, 1.0]];
        let file = glb(&[(big, [0.8; 3])], 0.0);
        let alone = Turntable::new(Model::parse(&file).expect("parses"));
        let mut model = Model::parse(&file).expect("parses");
        let blocker = key * 0.6;
        let (u, v) = (vec3(0.3, 0.0, 0.0), vec3(0.0, 0.0, 0.3));
        let start = model.vertices.len() as u32;
        for corner in [blocker - u - v, blocker + u - v, blocker + v] {
            model.vertices.push(Vertex {
                position: corner,
                normal: key,
                occlusion: 1.0,
            });
        }
        model.triangles.push([start, start + 1, start + 2]);
        model.material_of.push(0);
        let shaded = Turntable::new(model);
        // Same framing: both normalise to nearly the same sphere, so compare overall light.
        let brightness = |t: &Turntable| -> u64 {
            t.frame(-HERO, 48)
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| u64::from(p[1]))
                .sum()
        };
        assert!(brightness(&shaded) < brightness(&alone));
    }
}
