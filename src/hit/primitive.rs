use crate::{config::Float, hit::{Bound, Hit, HitRecord, aabb::AABB, instance::Animate, quad::{Quad, quad}, sphere::{Sphere, sphere}}, material::simple::Material, ray::Ray};

#[derive(Default)]
pub enum Primitive {
    #[default]
    None,
    Sphere(Sphere),
    Quad(Quad),
    Animate(Animate),
}

pub fn sphere_primitive(center: (Float, Float, Float), radius: Float, material: Material) -> Primitive {
    Primitive::Sphere(sphere(center, radius, material))
}

pub fn quad_primitive(origin: (Float, Float, Float), u: (Float, Float, Float), v: (Float, Float, Float), material: Material) -> Primitive {
    Primitive::Quad(quad(origin, u, v, material))
}

impl Hit for Primitive {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        match self {
            Primitive::None => None,
            Primitive::Sphere(s) => s.hit(r, t_min, t_max),
            Primitive::Quad(q) => q.hit(r, t_min, t_max),
            Primitive::Animate(a) => a.hit(r, t_min, t_max),
        }
    }
}

impl Bound for Primitive {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        match self {
            Primitive::None => AABB::default(),
            Primitive::Sphere(s) => s.bound(),
            Primitive::Quad(q) => q.bound(),
            Primitive::Animate(a) => a.bound(),
        }
    }
}