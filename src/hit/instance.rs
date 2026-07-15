use crate::{config::Float, hit::{bvh::AxisAlignedBound, aabb::AABB, Bound, Hit, HitRecord}, ray::Ray, vec3::Vec3};

#[inline(always)]
fn translate_hit(r: Ray, offset: Vec3, object: &dyn Hit, t_min: Float, t_max: Float) -> Option<HitRecord> {
    let moved_ray = Ray { origin: r.origin - offset, direction: r.direction, inv_direction: r.inv_direction, time: r.time };
    object.hit(moved_ray, t_min, t_max).and_then(|mut hit| { hit.pos += offset; Some(hit)})
}

#[inline(always)]
fn translate_bound(offset: Vec3, object: &dyn Bound<HitType=AABB>) -> AABB {
    let b = object.bound();
    AABB {
        x: (b.x.min + offset.x, b.x.max + offset.x).into(),
        y: (b.y.min + offset.y, b.y.max + offset.y).into(),
        z: (b.z.min + offset.z, b.z.max + offset.z).into(),
    }
}

pub struct Translate {
    pub offset: Vec3,
    pub object: Box<dyn AxisAlignedBound + Send + Sync>,
}

impl Hit for Translate {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        translate_hit(r, self.offset, self.object.as_ref(), t_min, t_max)
    }
}

impl Bound for Translate {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        translate_bound(self.offset, self.object.as_ref())
    }
}

pub enum Interpolation {
    Linear,
    Custom(fn(Float) -> Float),
}

impl Interpolation {
    pub fn apply(&self, t: Float) -> Float {
        match self {
            Interpolation::Linear => t,
            Interpolation::Custom(f) => f(t),
        }
    }

}
pub struct Animate {
    pub offset_start: Vec3,
    pub offset_end: Vec3,
    pub interpolation: Interpolation,
    pub object: Box<dyn AxisAlignedBound + Send + Sync>,
}

impl Hit for Animate {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        let offset = self.offset_start + self.interpolation.apply(r.time) * (self.offset_end - self.offset_start);
        translate_hit(r, offset, self.object.as_ref(), t_min, t_max)
    }
}

impl Bound for Animate {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        let b1 = translate_bound(self.offset_start, self.object.as_ref());
        let b2 = translate_bound(self.offset_end, self.object.as_ref());
        AABB::enclosing(b1, b2)
    }
}

#[cfg(test)]
mod tests {
    use crate::{config::Float, hit::{Hit, instance::{Animate, Interpolation, Translate}, sphere::sphere}, material::simple::lambertian, ray::ray};

    #[test]
    fn test_translate() {
        let s = sphere((0., 0., -1.), 0.5, lambertian((0.7, 0.3, 0.3)));
        let t = Translate { offset: vec3!(0., 1., 0.), object: Box::new(s) };
        let s2 = sphere((0., 1., -1.), 0.5, lambertian((0.7, 0.3, 0.3)));

        let r = ray!((0, 1, 0) -> (0, 0, -1));
        assert_eq!(t.hit(r, 0.001, Float::INFINITY), s2.hit(r, 0.001, Float::INFINITY));
    }

    #[test]
    fn test_animate() {
        let s = sphere((0., 0., -1.), 0.5, lambertian((0.7, 0.3, 0.3)));
        let a = Animate {
            offset_start: vec3!(0., 0., 0.),
            offset_end: vec3!(0., 1., 0.),
            interpolation: Interpolation::Linear,
            object: Box::new(s)
        };
        let s2 = sphere((0., 0.5, -1.), 0.5, lambertian((0.7, 0.3, 0.3)));
        let s3 = sphere((0., 1., -1.), 0.5, lambertian((0.7, 0.3, 0.3)));

        let r = ray!((0, 0, 0) -> (0, 0, -1));
        let r2 = ray(vec3!(0., 0.5, 0.), vec3!(0., 0., -1.), 0.5);
        let r3 = ray(vec3!(0., 1., 0.), vec3!(0., 0., -1.), 1.0);

        assert_eq!(a.hit(r, 0.001, Float::INFINITY), s.hit(r, 0.001, Float::INFINITY));
        assert_eq!(a.hit(r2, 0.001, Float::INFINITY), s2.hit(r2, 0.001, Float::INFINITY));
        assert_eq!(a.hit(r3, 0.001, Float::INFINITY), s3.hit(r3, 0.001, Float::INFINITY));
    }
}