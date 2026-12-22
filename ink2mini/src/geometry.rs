//! Build renderable meshes from the yaMEL scene.
//!
//! Supported primitive: spheres (`polySphere`, `makeNurbSphere`). The
//! geometry of a primitive is placed on the parent transform chain of the
//! mesh shape it drives (via `connectAttr "<primitive>.out" "<shape>.i"`),
//! exactly like Maya does: the mesh shape owns the geometry; its parent
//! chain controls its world transform.

use crate::scene::{AttrValue, Scene};

/// A triangle in world space.
#[derive(Debug, Clone)]
pub struct WorldMesh {
    pub node_id: u32,
    pub node_name: String,
    pub verts: Vec<[f32; 3]>,
    /// World-space normals (rotation/scale applied to unit normals).
    pub normals: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
}

/// A 4x4 affine transform (column-major look), enough to compose
/// translate*rotate*scale chains.
#[derive(Debug, Clone, Copy, Default)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub fn identity() -> Self {
        Mat4([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// Translate by t, rotate by euler angles (degrees, XYZ XYZ order) by r,
    /// scale by s. Result: T * R(x) * R(y) * R(z) * S
    pub fn local(t: [f32; 3], r: [f32; 3], s: [f32; 3]) -> Self {
        let (rx, ry, rz) = (r[0].to_radians(), r[1].to_radians(), r[2].to_radians());
        // Rotation about X.
        let cosx = rx.cos();
        let sinx = rx.sin();
        let rx_m = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, cosx, -sinx, 0.0],
            [0.0, sinx, cosx, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        // Rotation about Y.
        let cosy = ry.cos();
        let siny = ry.sin();
        let ry_m = [
            [cosy, 0.0, siny, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [-siny, 0.0, cosy, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        // Rotation about Z.
        let cosz = rz.cos();
        let sinz = rz.sin();
        let rz_m = [
            [cosz, -sinz, 0.0, 0.0],
            [sinz, cosz, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let rot = Mat4::mult(&Mat4(rx_m), &Mat4(ry_m));
        let rot = Mat4::mult(&rot, &Mat4(rz_m));
        let scale = Mat4([
            [s[0], 0.0, 0.0, 0.0],
            [0.0, s[1], 0.0, 0.0],
            [0.0, 0.0, s[2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let trans = Mat4([
            [1.0, 0.0, 0.0, t[0]],
            [0.0, 1.0, 0.0, t[1]],
            [0.0, 0.0, 1.0, t[2]],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        // T * R * S (row-vector form: result = T * (R * S))
        let rs = Mat4::mult(&rot, &scale);
        Mat4::mult(&trans, &rs)
    }

    pub fn mult(a: &Mat4, b: &Mat4) -> Mat4 {
        let mut out = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += a.0[r][k] * b.0[k][c];
                }
                out[r][c] = sum;
            }
        }
        Mat4(out)
    }

    pub fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = p;
        [
            self.0[0][0] * x + self.0[0][1] * y + self.0[0][2] * z + self.0[0][3],
            self.0[1][0] * x + self.0[1][1] * y + self.0[1][2] * z + self.0[1][3],
            self.0[2][0] * x + self.0[2][1] * y + self.0[2][2] * z + self.0[2][3],
        ]
    }
}

fn attr_f32(node_attr: Option<&AttrValue>) -> Option<[f32; 3]> {
    match node_attr {
        Some(AttrValue::Vec3([x, y, z])) => Some([*x as f32, *y as f32, *z as f32]),
        Some(AttrValue::Float(n)) => Some([*n as f32, *n as f32, *n as f32]),
        Some(AttrValue::FloatList(v)) if v.len() >= 3 => {
            Some([v[0] as f32, v[1] as f32, v[2] as f32])
        }
        _ => None,
    }
}

fn local_transform(scene: &Scene, idx: usize) -> Mat4 {
    let node = &scene.nodes[idx];
    let t = attr_f32(node.attributes.get(".t")).unwrap_or([0.0, 0.0, 0.0]);
    let r = attr_f32(node.attributes.get(".r")).unwrap_or([0.0, 0.0, 0.0]);
    let s = attr_f32(node.attributes.get(".s")).unwrap_or([1.0, 1.0, 1.0]);
    Mat4::local(t, r, s)
}

/// World transform of `node_idx`: the chain of ancestors' transforms,
/// composed top-down. Only transform ancestors count.
pub fn world_transform(scene: &Scene, node_idx: usize) -> Mat4 {
    let mut chain = Vec::new();
    let mut idx = node_idx;
    // Collect ancestors (up to 32 deep to guard against parent cycles).
    for _ in 0..32 {
        let node = &scene.nodes[idx];
        chain.push(local_transform(scene, idx));
        match &node.parent {
            Some(parent_name) => match scene.find_by_name(parent_name) {
                Some(pi) if pi != idx => idx = pi,
                _ => break,
            },
            None => break,
        }
    }
    // Chain is node-first (bottom-up). world = parent * ... * local
    let mut world = Mat4::identity();
    for m in chain.iter().rev() {
        world = Mat4::mult(m, &world);
    }
    world
}

fn sphere_mesh(radius: f32, slices: usize, stacks: usize) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let slices = slices.max(4);
    let stacks = stacks.max(3);
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    for i in 0..=stacks {
        let theta = std::f32::consts::PI * (i as f32) / (stacks as f32);
        let st = theta.sin();
        let ct = theta.cos();
        for j in 0..=slices {
            let phi = 2.0 * std::f32::consts::PI * (j as f32) / (slices as f32);
            let sp = phi.sin();
            let cp = phi.cos();
            let x = radius * st * cp;
            let y = radius * ct;
            let z = radius * st * sp;
            verts.push([x, y, z]);
            let len = (x * x + y * y + z * z).sqrt();
            normals.push([x / len, y / len, z / len]);
        }
    }
    let ring = slices + 1;
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for i in 0..stacks {
        for j in 0..slices {
            let a = (i * ring + j) as u32;
            let b = (i * ring + j + 1) as u32;
            let c = ((i + 1) * ring + j) as u32;
            let d = ((i + 1) * ring + j + 1) as u32;
            tris.push([a, c, b]);
            tris.push([b, c, d]);
        }
    }
    (verts, normals, tris)
}

fn parse_radius_slices_stacks(node: &crate::scene::Node) -> (f32, usize, usize) {
    let radius = match node.attributes.get(".r") {
        Some(AttrValue::Float(n)) => *n as f32,
        Some(AttrValue::FloatList(v)) if !v.is_empty() => v[0] as f32,
        Some(AttrValue::Vec3([x, ..])) => *x as f32,
        _ => 1.0,
    };
    let slices = node
        .attributes
        .get(".sa")
        .and_then(|v| match v {
            AttrValue::Float(n) => Some(*n as usize),
            AttrValue::FloatList(v) if !v.is_empty() => Some(v[0] as usize),
            AttrValue::Vec3([x, ..]) => Some(*x as usize),
            _ => None,
        })
        .unwrap_or(24);
    let stacks = node
        .attributes
        .get(".sh")
        .and_then(|v| match v {
            AttrValue::Float(n) => Some(*n as usize),
            AttrValue::FloatList(v) if !v.is_empty() => Some(v[0] as usize),
            AttrValue::Vec3([x, ..]) => Some(*x as usize),
            _ => None,
        })
        .unwrap_or(24);
    (radius, slices.max(4).min(256), stacks.max(3).min(256))
}

/// Build all world-space meshes in the scene.
pub fn build_scene_meshes(scene: &Scene) -> Vec<WorldMesh> {
    let mut meshes = Vec::new();
    for idx in 0..scene.nodes.len() {
        let node_type = scene.nodes[idx].node_type.clone();
        // Primitives we can render as spheres.
        if node_type != "polySphere" && node_type != "makeNurbSphere" {
            continue;
        }
        let node = &scene.nodes[idx];
        let (radius, slices, stacks) = parse_radius_slices_stacks(node);
        let (local_verts, local_normals, tris) = sphere_mesh(radius, slices, stacks);

        // Find the shape node this primitive drives.
        let out_src = format!("{}.out", node.name);
        let os_src = format!("{}.os", node.name);
        let mut target: Option<usize> = None;
        for (s, d) in &scene.connections {
            let s = s.trim_end();
            if s == out_src || s == os_src {
                if let Some((shape_name, _)) = d.split_once('.') {
                    target = scene.find_by_name(shape_name);
                    break;
                }
            }
        }

        let shape_idx = target.unwrap_or(idx);
        let world = world_transform(scene, shape_idx);

        // Transform vertices and normals (normals: rotate only).
        let mut w_verts: Vec<[f32; 3]> = Vec::with_capacity(local_verts.len());
        let mut w_normals: Vec<[f32; 3]> = Vec::with_capacity(local_verts.len());
        for (v, n) in local_verts.iter().zip(local_normals.iter()) {
            w_verts.push(world.apply(*v));
            let rotated = world.apply([n[0], n[1], n[2]]);
            let len = (rotated[0] * rotated[0] + rotated[1] * rotated[1] + rotated[2] * rotated[2]).sqrt();
            if len > 1e-9 {
                w_normals.push([rotated[0] / len, rotated[1] / len, rotated[2] / len]);
            } else {
                w_normals.push(*n);
            }
        }
        let name = scene.nodes[shape_idx].name.clone();
        meshes.push(WorldMesh {
            node_id: scene.nodes[shape_idx].id,
            node_name: name,
            verts: w_verts,
            normals: w_normals,
            tris,
        });
    }
    meshes
}

/// Axis-aligned bounding box over all meshes (world space).
pub fn scene_bounds(meshes: &[WorldMesh]) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for m in meshes {
        for v in &m.verts {
            for i in 0..3 {
                min[i] = min[i].min(v[i]);
                max[i] = max[i].max(v[i]);
            }
        }
    }
    if min[0].is_infinite() {
        return None;
    }
    Some((min, max))
}
