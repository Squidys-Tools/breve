//! Light on a surface, in the studio `devices/studio.py` builds for Cycles: its five area lights
//! and its dark world, a metallic-roughness surface, and Blender's AgX view to show it.

use std::f32::consts::PI;

use super::glb::Material;
use super::vector::{Vec3, vec3};

pub struct Light {
    pub position: Vec3,
    /// The radius of a disc as big as the light: what softens its shadows and highlights.
    pub radius: f32,
    power: f32,
    colour: Vec3,
}

const fn light(position: Vec3, radius: f32, power: f32, colour: Vec3) -> Light {
    Light {
        position,
        radius,
        power,
        colour,
    }
}

const WHITE: Vec3 = vec3(1.0, 1.0, 1.0);

/// studio.py's lights, where they stand around the model scaled to a unit sphere; each radius is
/// that of a disc with its rectangle's area.
pub const LIGHTS: [Light; 5] = [
    light(vec3(-3.5, -4.0, 4.0), 2.26, 380.0, WHITE),
    light(vec3(4.5, -3.0, 1.0), 2.19, 90.0, vec3(0.92, 0.95, 1.0)),
    light(vec3(-4.0, 4.0, 2.5), 1.55, 600.0, WHITE),
    light(vec3(4.0, 4.0, 2.5), 1.55, 450.0, vec3(0.9, 0.95, 1.0)),
    light(vec3(0.0, 0.0, 6.0), 3.39, 120.0, WHITE),
];

/// Matches Cycles' brightness for Blender's area-light watts; set against its renders.
const EXPOSURE: f32 = 1.0 / (PI * PI);
const FLOOR: f32 = 0.004;
const SKY: f32 = 0.08;

/// The world's radiance seen looking along `direction`: a dark floor, a brighter sky.
fn world(direction: Vec3) -> f32 {
    FLOOR + (SKY - FLOOR) * (direction.z / 0.75).clamp(0.0, 1.0)
}

/// The radiance leaving a point at `normal` toward the eye along `view` (both unit), lit by each
/// light by the fraction in `lit`, and by the world but for `occlusion`.
pub fn radiance(
    point: Vec3,
    normal: Vec3,
    view: Vec3,
    material: &Material,
    occlusion: f32,
    lit: &[f32; LIGHTS.len()],
) -> Vec3 {
    let base = material.colour;
    let metallic = material.metallic;
    let roughness = material.roughness.max(0.04);
    let diffuse = base * (1.0 - metallic);
    let f0 = Vec3::splat(0.04).lerp(base, metallic);
    let n_v = normal.dot(view).max(1e-4);
    let alpha = roughness * roughness;

    let mut out = Vec3::ZERO;
    for (light, &lit) in LIGHTS.iter().zip(lit) {
        if lit <= 0.0 {
            continue;
        }
        let towards = light.position - point;
        let distance = towards.length();
        let l = towards * (1.0 / distance);
        let n_l = normal.dot(l);
        if n_l <= 0.0 {
            continue;
        }
        let irradiance = light.power * EXPOSURE * PI / (distance * distance) * n_l * lit;
        let h = (l + view).normalized();
        // A wider lobe for a bigger light, scaled so the highlight keeps its energy (Karis).
        let wide = (alpha + light.radius / (3.0 * distance)).min(1.0);
        let d = ggx(normal.dot(h).max(0.0), wide) * (alpha / wide).powi(2);
        let visibility = smith(n_v, n_l, wide);
        let fresnel = schlick(f0, h.dot(view).max(0.0));
        let specular = fresnel * (d * visibility);
        let reflected = diffuse * (1.0 / PI) + specular;
        out = out + reflected.scaled(light.colour) * irradiance;
    }

    // The world: diffuse from around the normal, a reflection blurred by roughness.
    let ambient = (world(normal) + 0.5 * (FLOOR + SKY)) * 0.5;
    let reflect = normal * (2.0 * n_v) - view;
    let mirror = world(reflect) + (ambient - world(reflect)) * roughness;
    let fresnel = schlick_rough(f0, n_v, roughness);
    out + (diffuse * ambient + fresnel * mirror) * occlusion
}

fn ggx(n_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d)
}

/// Height-correlated Smith visibility, with the 1/(4 n·l n·v) folded in.
fn smith(n_v: f32, n_l: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let v = n_l * (n_v * n_v * (1.0 - a2) + a2).sqrt();
    let l = n_v * (n_l * n_l * (1.0 - a2) + a2).sqrt();
    0.5 / (v + l).max(1e-6)
}

fn schlick(f0: Vec3, cos: f32) -> Vec3 {
    f0 + (Vec3::splat(1.0) - f0) * (1.0 - cos).powi(5)
}

fn schlick_rough(f0: Vec3, cos: f32, roughness: f32) -> Vec3 {
    let top = Vec3::splat(1.0 - roughness).max(f0);
    f0 + (top - f0) * (1.0 - cos).powi(5)
}

/// Linear scene radiance to display values in 0..=1, through a fit of Blender's AgX.
pub fn agx(colour: Vec3) -> Vec3 {
    const MIN_EV: f32 = -12.473_93;
    const MAX_EV: f32 = 4.026_069;
    let inset = mul(
        [
            0.842_479_06,
            0.042_328_24,
            0.042_375_655,
            0.078_433_6,
            0.878_468_6,
            0.078_433_6,
            0.079_223_745,
            0.079_166_13,
            0.879_143,
        ],
        colour,
    );
    let encode = |value: f32| {
        let ev = value.max(1e-10).log2().clamp(MIN_EV, MAX_EV);
        let x = (ev - MIN_EV) / (MAX_EV - MIN_EV);
        let (x2, x4) = (x * x, x * x * x * x);
        15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
            - 0.002_32
    };
    let encoded = vec3(encode(inset.x), encode(inset.y), encode(inset.z));
    let outset = mul(
        [
            1.196_879,
            -0.052_896_85,
            -0.052_971_635,
            -0.098_020_88,
            1.151_903_1,
            -0.098_043_45,
            -0.099_029_74,
            -0.098_961_18,
            1.151_073_7,
        ],
        encoded,
    );
    outset.max(Vec3::ZERO).min(Vec3::splat(1.0))
}

/// A 3×3 matrix, column-major, times a vector.
fn mul(m: [f32; 9], v: Vec3) -> Vec3 {
    vec3(
        m[0] * v.x + m[3] * v.y + m[6] * v.z,
        m[1] * v.x + m[4] * v.y + m[7] * v.z,
        m[2] * v.x + m[5] * v.y + m[8] * v.z,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: Material = Material {
        colour: vec3(0.5, 0.5, 0.5),
        metallic: 0.0,
        roughness: 0.5,
    };

    #[test]
    fn agx_is_monotonic_and_bounded() {
        let mut last = -1.0;
        for step in 0..200 {
            let value = agx(Vec3::splat(step as f32 / 20.0)).y;
            assert!((0.0..=1.0).contains(&value));
            assert!(value >= last, "{value} after {last}");
            last = value;
        }
        assert!(agx(Vec3::splat(0.18)).y > 0.3, "mid grey shows as mid grey");
    }

    #[test]
    fn the_key_light_lights_what_faces_it_and_shadows_take_it_away() {
        let key = LIGHTS[0].position.normalized();
        let view = vec3(0.0, -1.0, 0.3).normalized();
        let all = [1.0; LIGHTS.len()];
        let facing = radiance(key * 0.9, key, view, &GREY, 1.0, &all);
        let away = radiance(-key * 0.9, -key, view, &GREY, 1.0, &all);
        assert!(facing.y > away.y * 3.0, "{facing:?} against {away:?}");
        let mut shadowed = all;
        shadowed[0] = 0.0;
        assert!(radiance(key * 0.9, key, view, &GREY, 1.0, &shadowed).y < facing.y);
    }
}
