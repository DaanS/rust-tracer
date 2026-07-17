use crate::{camera::Camera, color::color_rgb, config::{Color, Film, Float}, hit::{Hit, bvh::LinearBvh, instance::{Animate, Interpolation}, primitive::{Primitive, sphere_primitive}, sphere::{Sphere, sphere}}, material::simple::{dielectric, lambertian, lambertian_texture, metal}, random::{random_float, random_in_range}, ray::Ray, texture::TextureRepository, vec3::{Vec3, vec3}};

pub struct Scene {
    pub objects: Box<dyn Hit + Send + Sync>,
    pub background_color: fn(Ray) -> Color,
    pub cam: Camera,
    pub texture_repository: TextureRepository,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { objects: Box::new(Vec::<Sphere>::new()), background_color: overcast_sky_background, cam: Camera::default(), texture_repository: TextureRepository::new() }
    }
}

pub fn overcast_sky_background(r: Ray) -> Color {
    let normalized_direction = r.direction.normalize();
    let a = (normalized_direction.y + 1.) * 0.5;
    (1. - a) * color_rgb(1., 1., 1.) + a * color_rgb(0.5, 0.7, 1.)
}

// TODO camera sort of belongs to scene, since it's an important part of the composition
// should camera own the film?

pub fn simple_scene(film: &Film) -> Scene {
    let center_sphere = sphere((0., 0., -1.), 0.5, lambertian((0.7, 0.3, 0.3)));
    let left_sphere = sphere((-1., 0., -1.), 0.5, dielectric(1.5));
    let right_sphere = sphere((1., 0., -1.), 0.5, metal((0.8, 0.6, 0.2), 0.1));
    let ground_sphere = sphere((0., -100.5, -1.), 100., lambertian((1., 1., 0.)));

    let cam = Camera::new(film, vec3!(0, 0, 0), vec3!(0, 0, -1), vec3!(0, 1, 0), 90., 1., 0.6, (0., 0.).into());

    Scene { objects: Box::new(vec![center_sphere, left_sphere, right_sphere, ground_sphere]), background_color: overcast_sky_background, cam, texture_repository: TextureRepository::new() }
}

pub fn random_scene(film: &Film) -> Scene {
    for _i in 0..40315 { random_float(); }

    let mut texture_repository = TextureRepository::new();

    let ground_sphere = sphere_primitive((0., -1000., 0.), 1000., lambertian((1., 1., 0.)));
    let glass_sphere = sphere_primitive((0., 1., 0.), 1., dielectric(1.5));
    let metal_sphere = sphere_primitive((4., 1., 0.), 1., metal((0.7, 0.6, 0.5), 0.));
    //let lamb_sphere = Box::new(sphere((-4., 1., 0.), 1., lambertian((0.7, 0.3, 0.3))));
    let lamb_sphere = sphere_primitive((-4., 1., 0.), 1., lambertian_texture(texture_repository.load_texture("res/earthmap.jpg")));
    let mut objects: Vec<Primitive> = vec![ground_sphere, glass_sphere, metal_sphere, lamb_sphere];

    for a in -11..11 {
        for b in -11..11 {
            let center = (a as Float + 0.9 * random_float(), 0.2, b as Float + 0.9 * random_float());

            if (Vec3::from(center) - vec3(4., 0.2, 0.)).length() > 0.9 {
                let mat_rng = random_float();
                // FIXME .into() after Color::random_in_range
                if mat_rng < 0.8 {
                    objects.push(Primitive::Animate(Animate {
                        offset_start: vec3(0., 0., 0.),
                        offset_end: vec3(0., random_in_range(0., 0.5), 0.),
                        interpolation: Interpolation::Linear,
                        object: Box::new(sphere_primitive(center, 0.2, lambertian(Color::random_in_range(0., 1.).into())))
                    }));
                } else if mat_rng < 0.95 {
                    objects.push(sphere_primitive(center, 0.2, metal(Color::random_in_range(0.5, 1.0).into(), random_in_range(0., 0.2))));
                } else {
                    objects.push(sphere_primitive(center, 0.2, dielectric(random_in_range(1.4, 1.6))));
                }
            }
        }
    }

    let cam = Camera::new(film, vec3!(13, 2, 3), vec3!(0, 0, 0), vec3!(0, 1, 0), 20., 10., 0.6, (0., 1.).into());

    Scene { objects: Box::new(LinearBvh::from_slice(objects.as_mut_slice())), background_color: overcast_sky_background, cam, texture_repository: texture_repository }
}