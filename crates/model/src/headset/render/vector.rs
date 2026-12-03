use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = vec3(0.0, 0.0, 0.0);

    pub fn splat(value: f32) -> Vec3 {
        vec3(value, value, value)
    }

    pub fn dot(self, other: Vec3) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Vec3) -> Vec3 {
        vec3(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The unit vector this way, or zero for a zero vector.
    pub fn normalized(self) -> Vec3 {
        let length = self.length();
        if length > f32::EPSILON {
            self * (1.0 / length)
        } else {
            Vec3::ZERO
        }
    }

    pub fn scaled(self, other: Vec3) -> Vec3 {
        vec3(self.x * other.x, self.y * other.y, self.z * other.z)
    }

    pub fn lerp(self, other: Vec3, t: f32) -> Vec3 {
        self + (other - self) * t
    }

    pub fn min(self, other: Vec3) -> Vec3 {
        vec3(
            self.x.min(other.x),
            self.y.min(other.y),
            self.z.min(other.z),
        )
    }

    pub fn max(self, other: Vec3) -> Vec3 {
        vec3(
            self.x.max(other.x),
            self.y.max(other.y),
            self.z.max(other.z),
        )
    }

    /// Turned `angle` radians about the vertical (z) axis, as Blender's turntable turns.
    pub fn turned(self, angle: f32) -> Vec3 {
        let (sin, cos) = angle.sin_cos();
        vec3(
            self.x * cos - self.y * sin,
            self.x * sin + self.y * cos,
            self.z,
        )
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, other: Vec3) -> Vec3 {
        vec3(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, other: Vec3) -> Vec3 {
        vec3(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, scale: f32) -> Vec3 {
        vec3(self.x * scale, self.y * scale, self.z * scale)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        vec3(-self.x, -self.y, -self.z)
    }
}

/// A 4×4 affine transform, column-major as glTF stores it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f32; 16]);

impl Affine {
    pub const IDENTITY: Affine = Affine([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// glTF's translation, rotation (a quaternion, x y z w) and scale, applied scale first.
    pub fn from_parts(translation: [f32; 3], rotation: [f32; 4], scale: [f32; 3]) -> Affine {
        let [x, y, z, w] = rotation;
        let [sx, sy, sz] = scale;
        let [tx, ty, tz] = translation;
        Affine([
            (1.0 - 2.0 * (y * y + z * z)) * sx,
            (2.0 * (x * y + z * w)) * sx,
            (2.0 * (x * z - y * w)) * sx,
            0.0,
            (2.0 * (x * y - z * w)) * sy,
            (1.0 - 2.0 * (x * x + z * z)) * sy,
            (2.0 * (y * z + x * w)) * sy,
            0.0,
            (2.0 * (x * z + y * w)) * sz,
            (2.0 * (y * z - x * w)) * sz,
            (1.0 - 2.0 * (x * x + y * y)) * sz,
            0.0,
            tx,
            ty,
            tz,
            1.0,
        ])
    }

    /// `self` after `inner`: a child's transform under its parent's.
    pub fn then(self, inner: Affine) -> Affine {
        let (a, b) = (self.0, inner.0);
        let mut out = [0.0; 16];
        for column in 0..4 {
            for row in 0..4 {
                out[column * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum();
            }
        }
        Affine(out)
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        let m = &self.0;
        vec3(
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
        )
    }

    /// A normal carried through the transform: by the cofactors, so a non-uniform scale keeps it
    /// at right angles to its surface.
    pub fn normal(&self, n: Vec3) -> Vec3 {
        let m = &self.0;
        let (c0, c1, c2) = (
            vec3(m[0], m[1], m[2]),
            vec3(m[4], m[5], m[6]),
            vec3(m[8], m[9], m[10]),
        );
        let (r0, r1, r2) = (c1.cross(c2), c2.cross(c0), c0.cross(c1));
        (r0 * n.x + r1 * n.y + r2 * n.z).normalized()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn a_quarter_turn_and_a_move() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let turn = Affine::from_parts([1.0, 0.0, 0.0], [0.0, 0.0, half, half], [2.0; 3]);
        assert!(close(turn.point(vec3(1.0, 0.0, 0.0)), vec3(1.0, 2.0, 0.0)));
        let parent = Affine::from_parts([0.0, 0.0, 5.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        assert!(close(
            parent.then(turn).point(Vec3::ZERO),
            vec3(1.0, 0.0, 5.0)
        ));
        assert!(close(
            vec3(1.0, 0.0, 0.0).turned(std::f32::consts::FRAC_PI_2),
            vec3(0.0, 1.0, 0.0)
        ));
    }

    #[test]
    fn normals_stay_square_to_a_stretched_surface() {
        let stretch = Affine::from_parts([0.0; 3], [0.0, 0.0, 0.0, 1.0], [4.0, 1.0, 1.0]);
        let slope = vec3(1.0, 1.0, 0.0).normalized();
        let along = stretch.point(vec3(1.0, -1.0, 0.0));
        assert!(stretch.normal(slope).dot(along).abs() < 1e-5);
    }
}
