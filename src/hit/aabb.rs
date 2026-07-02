use std::{mem::swap, ops::Index};

use crate::{config::Float, ray::Ray, util::Interval, vec3::Point};


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AABB {
    pub x: Interval,
    pub y: Interval,
    pub z: Interval,
}

impl AABB {
    pub const MIN_LENGTH: Float = 1e-4;
    pub const HALF_MIN_LENGTH: Float = Self::MIN_LENGTH / 2.;

    pub fn new(x: Interval, y: Interval, z: Interval) -> Self {
        let mut aabb = AABB { x, y, z };
        aabb.pad_to_minimum();
        aabb
    }

    pub fn from_points(a: Point, b: Point) -> Self {
        let mut aabb = AABB {
            x: if a.x < b.x { (a.x, b.x).into() } else { (b.x, a.x).into() },
            y: if a.y < b.y { (a.y, b.y).into() } else { (b.y, a.y).into() },
            z: if a.z < b.z { (a.z, b.z).into() } else { (b.z, a.z).into() }
        };
        aabb.pad_to_minimum();
        aabb
    }

    pub fn enclosing(a: AABB, b: AABB) -> Self {
        let mut aabb = AABB {
            x: Interval::enclosing(a.x, b.x),
            y: Interval::enclosing(a.y, b.y),
            z: Interval::enclosing(a.z, b.z),
        };
        aabb.pad_to_minimum();
        aabb
    }

    pub fn extended_to(a: AABB, p: Point) -> Self {
        let mut aabb = AABB {
            x: a.x.extended_to(p.x),
            y: a.y.extended_to(p.y),
            z: a.z.extended_to(p.z),
        };
        aabb.pad_to_minimum();
        aabb
    }

    fn pad_to_minimum(&mut self) {
        if self.x.length() < Self::MIN_LENGTH {
            let mid = (self.x.min + self.x.max) / 2.;
            self.x.min = mid - Self::HALF_MIN_LENGTH;
            self.x.max = mid + Self::HALF_MIN_LENGTH;
        }
        if self.y.length() < Self::MIN_LENGTH {
            let mid = (self.y.min + self.y.max) / 2.;
            self.y.min = mid - Self::HALF_MIN_LENGTH;
            self.y.max = mid + Self::HALF_MIN_LENGTH;
        }
        if self.z.length() < Self::MIN_LENGTH {
            let mid = (self.z.min + self.z.max) / 2.;
            self.z.min = mid - Self::HALF_MIN_LENGTH;
            self.z.max = mid + Self::HALF_MIN_LENGTH;
        }
    }

    pub fn longest_axis(&self) -> usize {
        let x_len = self.x.length();
        let y_len = self.y.length();
        let z_len = self.z.length();

        if x_len >= y_len && x_len >= z_len {
            0
        } else if y_len >= z_len {
            1
        } else {
            2
        }
    }

    pub fn intersects(&self, r: Ray, mut t_min: Float, mut t_max: Float) -> bool {
        for i in 0..3 {
            let (min, max) = match i {
                0 => (self.x.min, self.x.max),
                1 => (self.y.min, self.y.max),
                _ => (self.z.min, self.z.max),
            };
            let inv_d = r.inv_direction[i];
            let mut t0 = (min - r.origin[i]) * inv_d;
            let mut t1 = (max - r.origin[i]) * inv_d;

            if t1 < t0 { swap(&mut t0, &mut t1); }
            if t0 > t_min { t_min = t0; }
            if t1 < t_max { t_max = t1; }

            if t_max <= t_min {
                return false;
            }
        }
        true
    }

    pub fn relative_position_of(&self, p: Point, axis: usize) -> Float {
        (p[axis] - self[axis].min) / self[axis].length()
    }

    pub fn surface_area(&self) -> Float {
        let x_len = self.x.length();
        let y_len = self.y.length();
        let z_len = self.z.length();
        2. * (x_len * y_len + x_len * z_len + y_len * z_len)
    }

    pub fn center(&self) -> Point {
        (
            (self.x.min + self.x.max) / 2.,
            (self.y.min + self.y.max) / 2.,
            (self.z.min + self.z.max) / 2.,
        ).into()
    }
}

impl Index<usize> for AABB {
    type Output = Interval;

    fn index(&self, index: usize) -> &Self::Output {
        match index {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }
}

impl Default for AABB {
    fn default() -> Self {
        AABB {
            x: (Float::MAX, Float::MIN).into(),
            y: (Float::MAX, Float::MIN).into(),
            z: (Float::MAX, Float::MIN).into(),
        }
    }
}

#[test]
fn test_aabb() {
    let a = vec3!(0, 0, 0);
    let b = vec3!(1, 1, 1);
    let aabb = AABB::from_points(a, b);

    assert!(aabb.intersects(ray!((0.5, 0.5, -0.5) -> (0, 0, 1)), 0., Float::MAX));
    assert!(!aabb.intersects(ray!((1.5, 1.5, -0.5) -> (0, 0, 1)), 0., Float::MAX));

    let c = vec3!(1, 1, 0);
    let aabb2 = AABB::from_points(a, c);
    assert!(aabb2.intersects(ray!((0.5, 0.5, -0.5) -> (0, 0, 1)), 0., Float::MAX));
    assert!(!aabb2.intersects(ray!((1.5, 1.5, -0.5) -> (0, 0, 1)), 0., Float::MAX));
    assert_eq!(aabb2.z.max - aabb2.z.min, AABB::MIN_LENGTH);

    let c = (2., 3., 4.).into();
    let aabb01 = AABB::from_points(a, b);
    let aabb12 = AABB::from_points(b, c);
    let aabb02 = AABB::from_points(a, c);
    assert_eq!(AABB::enclosing(aabb01, aabb12), aabb02);
    assert_eq!(AABB::extended_to(aabb01, c), aabb02);
    assert_eq!(AABB::extended_to(aabb12, a), aabb02);

    assert_eq!(aabb02.center(), (1., 1.5, 2.).into());
    assert_eq!(aabb02.surface_area(), 2. * (2. * 3. + 2. * 4. + 3. * 4.));
    assert_eq!(aabb02.longest_axis(), 2);

    assert_eq!(aabb02.relative_position_of((1., 2., 3.).into(), 0), 0.5);
    assert_eq!(aabb02.relative_position_of((1., -1.5, 3.).into(), 1), -0.5);
    assert_eq!(aabb02.relative_position_of((1., 2., 6.).into(), 2), 1.5);
}