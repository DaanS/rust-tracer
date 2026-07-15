use std::{fmt::Debug, mem::take};

use crate::{config::Float, hit::{Bound, Hit, HitRecord, aabb::AABB, sphere::Sphere}, ray::Ray, util::Interval, vec3::Point};


pub trait AxisAlignedBound: Hit + Bound<HitType = AABB> {}
impl<T: Hit + Bound<HitType = AABB>> AxisAlignedBound for T {}

impl Bound for &mut [Box<dyn AxisAlignedBound + Send + Sync>] {
    type HitType = AABB;

    // TODO cache this probably (LazyCell or OnceCell maybe?)
    fn bound(&self) -> AABB {
        self.iter().fold(
            AABB::default(),
            |aabb, s| AABB::enclosing(aabb, s.bound())
        )
    }
}

impl Default for Box<dyn AxisAlignedBound + Send + Sync> {
    fn default() -> Self {
        Box::new(Sphere::default())
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct BvhSahBin {
    pub aabb: AABB,
    pub count: usize,
}

fn bucket_of(center: Float, interval: Interval, bucket_count: usize) -> usize {
    let bucket_index = ((center - interval.min) / interval.length() * bucket_count as Float).floor() as usize;
    bucket_index.min(bucket_count - 1)
}

fn partition_in_place<T, F>(slice: &mut [T], mut pred: F) -> usize
where F: FnMut(&T) -> bool {
    debug_assert!(slice.len() > 0, "Cannot partition an empty slice");

    let mut front_idx = 0;
    let mut back_idx = slice.len() - 1;
    while front_idx < back_idx {
        // find the first false element
        while front_idx < back_idx && pred(&slice[front_idx]) {
            front_idx += 1;
        }

        // find the last true element
        while front_idx < back_idx && !pred(&slice[back_idx]) {
            back_idx -= 1;
        }

        if front_idx < back_idx {
            slice.swap(front_idx, back_idx);
            front_idx += 1;
            back_idx -= 1;
        }
    }
    front_idx + if front_idx < slice.len() && pred(&slice[front_idx]) { 1 } else { 0 }
}

struct BvhBuildNode {
    pub center: Point,
    pub object: Box<dyn AxisAlignedBound + Send + Sync>,
}

fn binned_sah(build_nodes: &[BvhBuildNode], center_aabb: AABB, axis: usize, bucket_count: usize) -> (usize, Float) {
    let mut buckets = vec![BvhSahBin::default(); bucket_count];

    for node in build_nodes {
        let bucket_index = bucket_of(node.center[axis], center_aabb[axis], bucket_count);
        buckets[bucket_index].aabb = AABB::enclosing(buckets[bucket_index].aabb, node.object.bound());
        buckets[bucket_index].count += 1;
    }

    let split_count = bucket_count - 1;
    let mut costs = vec![0.; split_count];

    let mut left_count = 0;
    let mut left_aabb = AABB::default();
    for i in 0..split_count {
        left_count += buckets[i].count;
        left_aabb = AABB::enclosing(left_aabb, buckets[i].aabb);
        costs[i] = left_count as Float * left_aabb.surface_area();
    }

    let mut right_count = 0;
    let mut right_aabb = AABB::default();
    for i in (0..split_count).rev() {
        right_count += buckets[i + 1].count;
        right_aabb = AABB::enclosing(right_aabb, buckets[i + 1].aabb);
        costs[i] += right_count as Float * right_aabb.surface_area();
    }

    costs.iter().enumerate().fold((0, Float::MAX), |(min_idx, min_cost), (idx, &cost)| {
        if cost < min_cost {
            (idx, cost)
        } else {
            (min_idx, min_cost)
        }
    })
}

pub struct Bvh {
    pub aabb: AABB,
    pub left: Box<dyn AxisAlignedBound + Send + Sync>,
    pub right: Box<dyn AxisAlignedBound + Send + Sync>,
}

impl Bvh {
    pub fn new(left: Box<dyn AxisAlignedBound + Send + Sync>, right: Box<dyn AxisAlignedBound + Send + Sync>) -> Self {
        let aabb = AABB::enclosing(left.bound(), right.bound());
        Bvh { aabb, left, right }
    }

    fn build_from_slice(nodes: &mut [BvhBuildNode]) -> Self {
        match nodes.len() {
            0 => panic!("Cannot create BVH from an empty slice"),
            1 => panic!("It makes no sense to create a BVH from a single object"),
            2 => { Bvh::new(take(&mut nodes[0].object), take(&mut nodes[1].object)) },
            _ => {
                let aabb = nodes.iter().fold(
                    AABB::default(),
                    |aabb, node| AABB::enclosing(aabb, node.object.bound())
                );

                let center_aabb = nodes.iter().fold(
                    AABB::default(),
                    |aabb, node| AABB::extended_to(aabb, node.center)
                );

                let bucket_count = 8;
                let mut best_axis = center_aabb.longest_axis();
                let mut best_split_bucket_idx = 0;
                let mut best_cost = Float::MAX;
                for axis in 0..3 {
                    let (split_bucket_idx, cost) = binned_sah(nodes, center_aabb, axis, bucket_count);
                    if cost < best_cost {
                        best_axis = axis;
                        best_split_bucket_idx = split_bucket_idx;
                        best_cost = cost;
                    }
                }

                // TODO compare cost to creating a leaf node
                // TODO do we even support leaf nodes with multiple primitives?

                let mut split_idx = partition_in_place(nodes, |node| {
                    bucket_of(node.center[best_axis], center_aabb[best_axis], bucket_count) <= best_split_bucket_idx
                });

                if split_idx == 0 || split_idx == nodes.len() {
                    // all objects ended up in the same bucket, so just split in half
                    nodes.sort_by(|a, b| a.center[best_axis].partial_cmp(&b.center[best_axis]).unwrap());
                    split_idx = nodes.len() / 2;
                }

                let (left_objects, right_objects) = nodes.split_at_mut(split_idx);
                Bvh {
                    aabb,
                    left: if left_objects.len() == 1 {
                        take(&mut left_objects[0].object)
                    } else {
                        Box::new(Bvh::build_from_slice(left_objects))
                    },
                    right: if right_objects.len() == 1 {
                        take(&mut right_objects[0].object)
                    } else {
                        Box::new(Bvh::build_from_slice(right_objects))
                    }
                }
            }
        }
    }

    pub fn from_slice(objects: &mut [Box<dyn AxisAlignedBound + Send + Sync>]) -> Self {
        let mut build_nodes = objects.iter_mut().map(|obj| {
            BvhBuildNode {
                center: obj.bound().center(),
                object: take(obj),
            }
        }).collect::<Vec<_>>();
        Self::build_from_slice(&mut build_nodes)
    }
}

impl Hit for Bvh {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        if !self.aabb.intersects(r, t_min, t_max) {
            return None;
        }

        let left_hit = self.left.hit(r, t_min, t_max);
        let right_hit = self.right.hit(r, t_min,
            if let Some(ref left_hit) = left_hit { left_hit.t } else { t_max }
        );

        match (left_hit, right_hit) {
            (Some(_l), Some(r)) => {
                // if left was hit, right only checks for closer hits, so if it's hit too it must be closer than left
                Some(r)
            },
            (Some(l), None) => Some(l),
            (None, Some(r)) => Some(r),
            (None, None) => None,
        }
    }
}

impl Bound for Bvh {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        self.aabb
    }
}

impl Debug for Bvh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bvh")
            .field("aabb", &self.aabb)
            .field("left", &self.left.bound())
            .field("right", &self.right.bound())
            .finish()
    }
}

pub struct BvhAggregate {
    pub objects: Vec<Box<dyn AxisAlignedBound + Send + Sync>>,
    pub root: BvhNode,
}

impl BvhAggregate {
    pub fn from_slice(objects: &mut [Box<dyn AxisAlignedBound + Send + Sync>]) -> Self {
        let mut build_nodes = objects.iter_mut().map(|obj| {
            BvhBuildNode {
                center: obj.bound().center(),
                object: take(obj),
            }
        }).collect::<Vec<_>>();
        let mut objects_vec = Vec::with_capacity(objects.len());
        let root = BvhNode::build_from_slice(&mut build_nodes, &mut objects_vec);
        Self { objects: objects_vec, root }
    }
}

impl Hit for BvhAggregate {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        self.root.hit(r, t_min, t_max, &self.objects)
    }
}

impl Bound for BvhAggregate {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        self.root.aabb
    }
}

pub struct BvhNode {
    pub aabb: AABB,
    pub left: Option<Box<BvhNode>>,
    pub right: Option<Box<BvhNode>>,
    pub object_offset: usize,
    pub object_count: usize,
    pub axis: usize,
}

impl BvhNode {
    fn build_from_slice(nodes: &mut [BvhBuildNode], objects: &mut Vec<Box<dyn AxisAlignedBound + Send + Sync>>) -> Self {
        match nodes.len() {
            0 => panic!("Cannot create BVH from an empty slice"),
            //1 => panic!("It makes no sense to create a BVH from a single object"),
            _ => {
                let aabb = nodes.iter().fold(
                    AABB::default(),
                    |aabb, node| AABB::enclosing(aabb, node.object.bound())
                );

                let center_aabb = nodes.iter().fold(
                    AABB::default(),
                    |aabb, node| AABB::extended_to(aabb, node.center)
                );

                let bucket_count = 16;
                let mut best_axis = center_aabb.longest_axis();
                let mut best_split_bucket_idx = 0;
                let mut best_cost = Float::MAX;
                for axis in 0..3 {
                    let (split_bucket_idx, cost) = binned_sah(nodes, center_aabb, axis, bucket_count);
                    if cost < best_cost {
                        best_axis = axis;
                        best_split_bucket_idx = split_bucket_idx;
                        best_cost = cost;
                    }
                }

                let max_leaf_objects = 1; // TODO retune if we ever stop using dynamic dispatch for objects
                let traversal_cost = 0.5;
                let split_cost = traversal_cost + best_cost / aabb.surface_area();
                if (nodes.len() as Float) < split_cost && nodes.len() <= max_leaf_objects {
                    // build a leaf node
                    let object_offset = objects.len();
                    let object_count = nodes.len();

                    for node in nodes {
                        objects.push(take(&mut node.object));
                    }

                    BvhNode {
                        aabb,
                        left: None,
                        right: None,
                        object_offset,
                        object_count,
                        axis: best_axis,
                    }
                } else {
                    // build an interior node
                    let mut split_idx = partition_in_place(nodes, |node| {
                        bucket_of(node.center[best_axis], center_aabb[best_axis], bucket_count) <= best_split_bucket_idx
                    });

                    if split_idx == 0 || split_idx == nodes.len() {
                        // all objects ended up in the same bucket, so just split in half
                        nodes.sort_by(|a, b| a.center[best_axis].partial_cmp(&b.center[best_axis]).unwrap());
                        split_idx = nodes.len() / 2;
                    }

                    let (left_objects, right_objects) = nodes.split_at_mut(split_idx);
                    BvhNode {
                        aabb,
                        left: Some(Box::new(BvhNode::build_from_slice(left_objects, objects))),
                        right: Some(Box::new(BvhNode::build_from_slice(right_objects, objects))),
                        object_offset: 0,
                        object_count: 0,
                        axis: best_axis,
                    }
                }
            }
        }
    }

    fn hit(&self, r: Ray, t_min: Float, t_max: Float, objects: &[Box<dyn AxisAlignedBound + Send + Sync>]) -> Option<HitRecord> {
        if !self.aabb.intersects(r, t_min, t_max) {
            return None;
        }

        if self.object_count > 0 { // leaf node
            debug_assert!(self.left.is_none() && self.right.is_none(), "Leaf node should not have children");

            let mut hit: Option<HitRecord> = None;
            let mut t = t_max;
            for i in self.object_offset..(self.object_offset + self.object_count) {
                if let Some(h) = objects[i].hit(r, t_min, t) {
                    t = h.t;
                    hit = Some(h);
                }
            }
            return hit;
        } else { // interior node
            debug_assert!(self.left.is_some() && self.right.is_some(), "Interior node should have children");

            let left_hit = self.left.as_ref().and_then(|left| left.hit(r, t_min, t_max, objects));
            let right_hit = self.right.as_ref().and_then(|right| right.hit(r, t_min,
                if let Some(ref left_hit) = left_hit { left_hit.t } else { t_max }, objects
            ));

            match (left_hit, right_hit) {
                (Some(_l), Some(r)) => {
                    // if left was hit, right only checks for closer hits, so if it's hit too it must be closer than left
                    Some(r)
                },
                (Some(l), None) => Some(l),
                (None, Some(r)) => Some(r),
                (None, None) => None,
            }
        }
    }

    fn count_nodes(&self) -> usize {
        if self.object_count > 0 { 1 } else {
            1 + self.left.as_ref().map_or(0, |n| n.count_nodes()) + self.right.as_ref().map_or(0, |n| n.count_nodes())
        }
    }
}

pub struct LinearBvh {
    pub nodes: Vec<LinearBvhNode>,
    pub objects: Vec<Box<dyn AxisAlignedBound + Send + Sync>>,
}

fn linearize_bvh(node: &BvhNode, nodes: &mut Vec<LinearBvhNode>) -> (usize, usize) {
    if node.object_count > 0 { // leaf node
        nodes.push(LinearBvhNode { aabb: node.aabb, offset: node.object_offset as u32, object_count: node.object_count as u32, axis: node.axis as u8 });
        (1, 1)
    } else { // interior node
        let cur_idx = nodes.len();
        nodes.push(LinearBvhNode { aabb: node.aabb, offset: 0, object_count: 0, axis: node.axis as u8 });
        let (left_size, left_depth) = linearize_bvh(node.left.as_ref().unwrap(), nodes);
        let (right_size, right_depth) = linearize_bvh(node.right.as_ref().unwrap(), nodes);
        nodes[cur_idx].offset = (cur_idx + 1 + left_size) as u32;

        (1 + left_size + right_size, 1 + left_depth.max(right_depth))
    }
}

impl LinearBvh {
    pub fn from_slice(objects: &mut [Box<dyn AxisAlignedBound + Send + Sync>]) -> Self {
        let mut build_nodes = objects.iter_mut().map(|obj| {
            BvhBuildNode {
                center: obj.bound().center(),
                object: take(obj),
            }
        }).collect::<Vec<_>>();
        let mut objects_vec = Vec::with_capacity(objects.len());
        let root = BvhNode::build_from_slice(&mut build_nodes, &mut objects_vec);

        let mut nodes = Vec::with_capacity(root.count_nodes());

        let (_size, depth) = linearize_bvh(&root, &mut nodes);
        if depth > 64 {
            panic!("LinearBvh depth {} exceeds maximum stack size of 64", depth);
        }

        Self { nodes, objects: objects_vec }
    }
}

impl Hit for LinearBvh {
    fn hit(&self, r: Ray, t_min: Float, t_max: Float) -> Option<HitRecord> {
        let mut hit: Option<HitRecord> = None;
        let mut t = t_max;
        let mut stack = [0usize; 64];
        let mut stack_ptr = 1;

        while stack_ptr > 0 {
            stack_ptr -= 1;
            let node_idx = stack[stack_ptr];
            let node = &self.nodes[node_idx];

            if !node.aabb.intersects(r, t_min, t) {
                continue;
            }

            if node.object_count > 0 { // leaf node
                for i in 0..node.object_count {
                    if let Some(h) = self.objects[(node.offset + i) as usize].hit(r, t_min, t) {
                        t = h.t;
                        hit = Some(h);
                    }
                }
            } else { // interior node
                if r.direction[node.axis as usize] < 0. {
                    stack[stack_ptr] = node_idx + 1;
                    stack_ptr += 1;
                    stack[stack_ptr] = node.offset as usize;
                    stack_ptr += 1;
                } else {
                    stack[stack_ptr] = node.offset as usize;
                    stack_ptr += 1;
                    stack[stack_ptr] = node_idx + 1;
                    stack_ptr += 1;
                }
            }
        }

        hit
    }
}

impl Bound for LinearBvh {
    type HitType = AABB;
    fn bound(&self) -> AABB {
        debug_assert!(!self.nodes.is_empty(), "LinearBvh has no nodes");
        self.nodes[0].aabb
    }
}

pub struct LinearBvhNode {
    pub aabb: AABB,
    pub offset: u32,
    pub object_count: u32,
    pub axis: u8,
}

#[cfg(test)]
use crate::{hit::sphere::sphere, material::simple::Material};

#[test]
fn test_partition_in_place() {
    let mut v = vec![3, 1, 2, 4, 5];
    let idx = partition_in_place(&mut v, |&x| x < 3);
    assert_eq!(idx, 2);
    assert!(v[..idx].iter().all(|&x| x < 3));
    assert!(v[idx..].iter().all(|&x| x >= 3));
    assert_eq!(v, vec![2, 1, 3, 4, 5]);

    let mut v = vec![2, 1, 3];
    let idx = partition_in_place(&mut v, |&x| x < 3);
    assert_eq!(idx, 2);
    assert_eq!(v, vec![2, 1, 3]);

    let idx = partition_in_place(&mut v, |&x| x < 4);
    assert_eq!(idx, 3);
    assert_eq!(v, vec![2, 1, 3]);

    let idx = partition_in_place(&mut v, |&x| x < 1);
    assert_eq!(idx, 0);
    assert_eq!(v, vec![2, 1, 3]);

    let mut v = vec![1, 1, 1];
    let idx = partition_in_place(&mut v, |&x| x < 2);
    assert_eq!(idx, 3);
    assert_eq!(v, vec![1, 1, 1]);
}

#[test]
fn test_bvh_hit() {
    let s1 = sphere((0., 0., 0.), 1., Material::None);
    let s2 = sphere((4., 0., 0.), 1., Material::None);
    let bvh = Bvh {
        aabb: AABB::enclosing(s1.bound(), s2.bound()),
        left: Box::new(s1),
        right: Box::new(s2),
    };

    let r1 = ray!((-2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    let r2 = ray!((6, 0, 0) -> (-1, 0, 0));
    assert_eq!(bvh.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    let r3 = ray!((2, -2, 0) -> (0, 1, 0));
    assert!(bvh.hit(r3, 0., Float::MAX).is_none());
    let r4 = ray!((2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r4, 0., Float::MAX), s2.hit(r4, 0., Float::MAX));
    let r5 = ray!((-1, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r5, 3., Float::MAX), s2.hit(r5, 3., Float::MAX));
    let r6 = ray!((0, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r6, 0., Float::MAX), s1.hit(r6, 0., Float::MAX));

    let bvh2 = Bvh::from_slice(&mut [Box::new(s1), Box::new(s2)]);
    assert_eq!(bvh.aabb, bvh2.aabb);

    let s3 = sphere((2., 2., 0.), 1., Material::None);
    let bvh3 = Bvh::from_slice(&mut [Box::new(s1), Box::new(s2), Box::new(s3)]);
    assert_eq!(bvh3.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    assert_eq!(bvh3.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    assert_eq!(bvh3.hit(r3, 0., Float::MAX), s3.hit(r3, 0., Float::MAX));
    assert!(bvh3.hit(ray!((2, 0, 0) -> (0, 0, 1)), 0., Float::MAX).is_none());
}

#[test]
fn test_bvh_aggregate_hit() {
    let s1 = sphere((0., 0., 0.), 1., Material::None);
    let s2 = sphere((4., 0., 0.), 1., Material::None);
    let bvh = BvhAggregate {
        root: BvhNode {
            aabb: AABB::enclosing(s1.bound(), s2.bound()),
            left: None,
            right: None,
            object_offset: 0,
            object_count: 2,
            axis: 0,
        },
        objects: vec![Box::new(s1), Box::new(s2)],
    };

    let r1 = ray!((-2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    let r2 = ray!((6, 0, 0) -> (-1, 0, 0));
    assert_eq!(bvh.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    let r3 = ray!((2, -2, 0) -> (0, 1, 0));
    assert!(bvh.hit(r3, 0., Float::MAX).is_none());
    let r4 = ray!((2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r4, 0., Float::MAX), s2.hit(r4, 0., Float::MAX));
    let r5 = ray!((-1, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r5, 3., Float::MAX), s2.hit(r5, 3., Float::MAX));
    let r6 = ray!((0, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r6, 0., Float::MAX), s1.hit(r6, 0., Float::MAX));

    let bvh2 = BvhAggregate::from_slice(&mut [Box::new(s1), Box::new(s2)]);
    assert_eq!(bvh.bound(), bvh2.bound());

    let s3 = sphere((2., 2., 0.), 1., Material::None);
    let bvh3 = BvhAggregate::from_slice(&mut [Box::new(s1), Box::new(s2), Box::new(s3)]);
    assert_eq!(bvh3.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    assert_eq!(bvh3.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    assert_eq!(bvh3.hit(r3, 0., Float::MAX), s3.hit(r3, 0., Float::MAX));
    assert!(bvh3.hit(ray!((2, 0, 0) -> (0, 0, 1)), 0., Float::MAX).is_none());
}

#[test]
fn test_bvh_coincident_centroids() {
    // degenerate case where all objects fall into the same SAH bucket
    let s = sphere((0., 0., 0.), 1., Material::None);
    let mut objects: Vec<Box<dyn AxisAlignedBound + Send + Sync>> =
        (0..5).map(|_| Box::new(s) as Box<dyn AxisAlignedBound + Send + Sync>).collect();
    let bvh = Bvh::from_slice(&mut objects);

    // the tree must still resolve hits correctly against the coincident spheres.
    let r = ray!((-2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r, 0., Float::MAX), s.hit(r, 0., Float::MAX));
    assert!(bvh.hit(ray!((0, 3, 0) -> (0, 1, 0)), 0., Float::MAX).is_none());
}

#[test]
fn test_bvh_aggregate_coincident_centroids() {
    // degenerate case where all objects fall into the same SAH bucket
    let s = sphere((0., 0., 0.), 1., Material::None);
    let mut objects: Vec<Box<dyn AxisAlignedBound + Send + Sync>> =
        (0..5).map(|_| Box::new(s) as Box<dyn AxisAlignedBound + Send + Sync>).collect();
    let bvh = BvhAggregate::from_slice(&mut objects);

    // the tree must still resolve hits correctly against the coincident spheres.
    let r = ray!((-2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r, 0., Float::MAX), s.hit(r, 0., Float::MAX));
    assert!(bvh.hit(ray!((0, 3, 0) -> (0, 1, 0)), 0., Float::MAX).is_none());
}

#[test]
fn test_linearize() {
    let bvh = BvhNode {
        aabb: AABB::default(),
        left: Some(Box::new(BvhNode {
            aabb: AABB::default(),
            left: None,
            right: None,
            object_offset: 0,
            object_count: 2,
            axis: 0,
        })),
        right: Some(Box::new(BvhNode {
            aabb: AABB::default(),
            left: None,
            right: None,
            object_offset: 2,
            object_count: 2,
            axis: 0,
        })),
        object_offset: 0,
        object_count: 0,
        axis: 0,
    };

    let mut nodes = Vec::new();
    let (size, depth) = linearize_bvh(&bvh, &mut nodes);
    assert_eq!(size, 3);
    assert_eq!(depth, 2);
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].offset, 2);
    assert_eq!(nodes[0].object_count, 0);
    assert_eq!(nodes[1].offset, 0);
    assert_eq!(nodes[1].object_count, 2);
    assert_eq!(nodes[2].offset, 2);
    assert_eq!(nodes[2].object_count, 2);
}

#[test]
fn test_linear_bvh_hit() {
    let s1 = sphere((0., 0., 0.), 1., Material::None);
    let s2 = sphere((4., 0., 0.), 1., Material::None);
    let bvh = LinearBvh {
        nodes: vec![
            LinearBvhNode { aabb: AABB::enclosing(s1.bound(), s2.bound()), offset: 2, object_count: 0, axis: 0 },
            LinearBvhNode { aabb: s1.bound(), offset: 0, object_count: 1, axis: 0 },
            LinearBvhNode { aabb: s2.bound(), offset: 1, object_count: 1, axis: 0 },
        ],
        objects: vec![Box::new(s1), Box::new(s2)],
    };

    let r1 = ray!((-2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    let r2 = ray!((6, 0, 0) -> (-1, 0, 0));
    assert_eq!(bvh.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    let r3 = ray!((2, -2, 0) -> (0, 1, 0));
    assert!(bvh.hit(r3, 0., Float::MAX).is_none());
    let r4 = ray!((2, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r4, 0., Float::MAX), s2.hit(r4, 0., Float::MAX));
    let r5 = ray!((-1, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r5, 3., Float::MAX), s2.hit(r5, 3., Float::MAX));
    let r6 = ray!((0, 0, 0) -> (1, 0, 0));
    assert_eq!(bvh.hit(r6, 0., Float::MAX), s1.hit(r6, 0., Float::MAX));

    let bvh2 = LinearBvh::from_slice(&mut [Box::new(s1), Box::new(s2)]);
    assert_eq!(bvh.bound(), bvh2.bound());

    let s3 = sphere((2., 2., 0.), 1., Material::None);
    let bvh3 = LinearBvh::from_slice(&mut [Box::new(s1), Box::new(s2), Box::new(s3)]);
    assert_eq!(bvh3.hit(r1, 0., Float::MAX), s1.hit(r1, 0., Float::MAX));
    assert_eq!(bvh3.hit(r2, 0., Float::MAX), s2.hit(r2, 0., Float::MAX));
    assert_eq!(bvh3.hit(r3, 0., Float::MAX), s3.hit(r3, 0., Float::MAX));
    assert!(bvh3.hit(ray!((2, 0, 0) -> (0, 0, 1)), 0., Float::MAX).is_none());
}
