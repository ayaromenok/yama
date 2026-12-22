//! Camera and software-painter's-algorithm viewport renderer.
//!
//! No external GPU dependencies: drawing happens with `egui`'s painter, so
//! the viewport renders identically on any machine (and in headless tests).

use crate::geometry::WorldMesh;

pub const FOV_Y: f32 = 0.7; // radians (~40°), Maya-ish

/// Camera orbiting a target. Maya-like conventions:
/// yaw  = rotation about the world Y axis (radians)
/// pitch = elevation above horizon (radians)
/// radius = distance to the target
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub target: [f32; 3],
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            target: [0.0, 0.0, 0.0],
            radius: 6.0,
            yaw: 0.55,
            pitch: 0.35,
        }
    }
}

impl Camera {
    pub fn eye(&self) -> [f32; 3] {
        let (sy, cy) = (self.yaw.sin(), self.yaw.cos());
        let (sp, cp) = (self.pitch.sin(), self.pitch.cos());
        let dir = [sy * cp, sp, cy * cp];
        let [tx, ty, tz] = self.target;
        [
            tx + dir[0] * self.radius,
            ty + dir[1] * self.radius,
            tz + dir[2] * self.radius,
        ]
    }

    pub fn forward(&self) -> [f32; 3] {
        let eye = self.eye();
        let f = [
            self.target[0] - eye[0],
            self.target[1] - eye[1],
            self.target[2] - eye[2],
        ];
        normalize(f)
    }

    pub fn right(&self) -> [f32; 3] {
        let f = self.forward();
        normalize(cross(f, [0.0, 1.0, 0.0]))
    }

    pub fn up(&self) -> [f32; 3] {
        let f = self.forward();
        let r = self.right();
        normalize(cross(r, f))
    }

    /// Rotation-only position of `p` on screen (used for labels/axes).
    pub fn project(&self, p: [f32; 3], rect: egui::Rect) -> Option<([f32; 2], f32)> {
        let eye = self.eye();
        let f = self.forward();
        let right = self.right();
        let up = self.up();
        let rel = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
        let z = dot(rel, f);
        if z < 0.05 {
            return None;
        }
        let x = dot(rel, right);
        let y = dot(rel, up);
        let focal = (rect.height() * 0.5) / (FOV_Y * 0.5).tan();
        let cx = rect.left() + rect.width() * 0.5;
        let cy = rect.top() + rect.height() * 0.5;
        let sx = cx + (x / z) * focal;
        let sy = cy - (y / z) * focal;
        Some(([sx, sy], z))
    }

    /// Screen-space position of a ray origin in front of the camera.
    /// Given the screen click position (in pixels) and the viewport rect,
    /// returns the world-space ray direction (unnormalized may be fine —
    /// normalize it).
    pub fn ray_from_screen(&self, click: [f32; 2], rect: egui::Rect) -> [f32; 3] {
        let f = self.forward();
        let right = self.right();
        let up = self.up();
        let focal = (rect.height() * 0.5) / (FOV_Y * 0.5).tan();
        let cx = rect.left() + rect.width() * 0.5;
        let cy = rect.top() + rect.height() * 0.5;
        let px = (click[0] - cx) / focal;
        let py = (cy - click[1]) / focal;
        // Camera-space direction: +z forward, +x right, +y up.
        let dir_cam = [px, py, 1.0];
        let d = normalize([
            dir_cam[0] * right[0] + dir_cam[1] * up[0] + dir_cam[2] * f[0],
            dir_cam[0] * right[1] + dir_cam[1] * up[1] + dir_cam[2] * f[1],
            dir_cam[0] * right[2] + dir_cam[1] * up[2] + dir_cam[2] * f[2],
        ]);
        d
    }
}

pub fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    [v[0] / len, v[1] / len, v[2] / len]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Axis-aligned camera fit: target = bounds center, radius = fit distance.
pub fn frame_camera_to_bounds(camera: &mut Camera, min: [f32; 3], max: [f32; 3]) {
    camera.target = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let extent = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]);
    let extent = extent.max(0.05);
    camera.radius = (extent * 1.9 + 0.9).max(2.0);
}

/// The render options for the viewport.
#[derive(Debug, Clone, Copy)]
pub struct RenderOpts {
    pub show_grid: bool,
    pub show_axes: bool,
    pub keep_lighting: bool,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts {
            show_grid: true,
            show_axes: true,
            keep_lighting: true,
        }
    }
}

pub fn bg_color() -> egui::Color32 { egui::Color32::from_rgb(0x24, 0x24, 0x2a) }
pub fn grid_color() -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(0x52, 0x52, 0x5c, 200) }
pub fn axis_x() -> egui::Color32 { egui::Color32::from_rgb(0xe3, 0x55, 0x55) }
pub fn axis_y() -> egui::Color32 { egui::Color32::from_rgb(0x55, 0xd2, 0x55) }
pub fn axis_z() -> egui::Color32 { egui::Color32::from_rgb(0x55, 0x8f, 0xe3) }

/// Light direction (normalized, world space).
fn light_dir() -> [f32; 3] {
    normalize([0.45, 0.9, 0.42])
}

/// Fill color for a flat-shaded face, given the mesh base color.
fn face_color(base: egui::Color32, normal: [f32; 3], intensity_boost: f32) -> egui::Color32 {
    let l = light_dir();
    let diffuse = dot(normal, l).max(0.0);
    let intensity = (0.35 + 0.65 * diffuse) * intensity_boost;
    let r = (base.r() as f32 * intensity).min(255.0) as u8;
    let g = (base.g() as f32 * intensity).min(255.0) as u8;
    let b = (base.b() as f32 * intensity).min(255.0) as u8;
    egui::Color32::from_rgb(r, g, b)
}

/// Draw the scene on the painter. `selection_id` (node id) highlights.
pub fn render_viewport(
    painter: &egui::Painter,
    rect: egui::Rect,
    meshes: &[WorldMesh],
    camera: &Camera,
    opts: RenderOpts,
    selection_id: Option<u32>,
    grid_y: f32,
    grid_extent: f32,
    grid_step: f32,
) {
    painter.rect_filled(rect, 0.0, bg_color());

    // ---- grid ----
    if opts.show_grid {
        let p = &painter;
        let line = |a: [f32; 3], b: [f32; 3]| {
            if let (Some(([ax, ay], _)), Some(([bx, by], _))) =
                (camera.project(a, rect), camera.project(b, rect))
            {
                p.line_segment(
                    [egui::pos2(ax, ay), egui::pos2(bx, by)],
                    egui::Stroke::new(1.0_f32, grid_color()),
                );
            }
        };
        let half = grid_extent;
        let steps = (half / grid_step) as i32;
        let mut i = -steps;
        while i <= steps {
            let t = i as f32 * grid_step;
            line([t, grid_y, -half], [t, grid_y, half]);
            line([-half, grid_y, t], [half, grid_y, t]);
            i += 1;
        }
    }

    // ---- axes ----
    if opts.show_axes {
        let origin = [0.0, 0.0, 0.0];
        let len = 0.9_f32;
        let spec = [
            ([len, 0.0, 0.0], axis_x(), "X"),
            ([0.0, len, 0.0], axis_y(), "Y"),
            ([0.0, 0.0, len], axis_z(), "Z"),
        ];
        for (d, color, label) in spec {
            if let (Some(([sx, sy], _)), Some(([ ex, ey], _))) = (
                camera.project(origin, rect),
                camera.project([origin[0] + d[0], origin[1] + d[1], origin[2] + d[2]], rect),
            ) {
                painter.line_segment(
                    [egui::pos2(sx, sy), egui::pos2(ex, ey)],
                    egui::Stroke::new(2.0_f32, color),
                );
                painter.text(
                    egui::pos2(ex, ey),
                    egui::Align2::LEFT_TOP,
                    label,
                    egui::FontId::monospace(11.0),
                    color,
                );
            }
        }
    }

    // ---- faces (painter's algorithm, far to near) ----
    struct Face {
        depth: f32,
        pts: Vec<egui::Pos2>,
        normal: [f32; 3],
        base: egui::Color32,
        boost: f32,
    }

    let mut faces: Vec<Face> = Vec::new();
    for m in meshes {
        let base: egui::Color32 = if Some(m.node_id) == selection_id {
            egui::Color32::from_rgb(0xe5, 0x7a, 0x33) // Maya selection orange
        } else {
            egui::Color32::from_rgb(0x8c, 0x99, 0xac) // cool clay gray
        };
        let boost = if Some(m.node_id) == selection_id { 1.35 } else { 1.0 };
        for tri in &m.tris {
            let a = m.verts[tri[0] as usize];
            let b = m.verts[tri[1] as usize];
            let c = m.verts[tri[2] as usize];
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = normalize(cross(ab, ac));
            let p = tri
                .iter()
                .map(|&i| camera.project(m.verts[i as usize], rect))
                .collect::<Vec<_>>();
            if p.iter().any(|x| x.is_none()) {
                continue;
            }
            let pts = p
                .iter()
                .map(|x| {
                    let (s, _) = x.unwrap();
                    egui::pos2(s[0], s[1])
                })
                .collect::<Vec<_>>();
            let depth = p.iter().map(|x| x.unwrap().1).sum::<f32>() / 3.0;
            faces.push(Face {
                depth,
                pts,
                normal: n,
                base,
                boost,
            });
        }
    }
    faces.sort_by(|a, b| b.depth.total_cmp(&a.depth)); // far first

    for f in &faces {
        let color = face_color(f.base, f.normal, f.boost);
        painter.add(egui::Shape::convex_polygon(
            f.pts.clone(),
            color,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(0x20, 0x20, 0x24, 110)),
        ));
    }

    // Selected gizmo text.
    if let Some(sel) = meshes.iter().find(|m| Some(m.node_id) == selection_id) {
        painter.text(
            egui::pos2(rect.left() + 8.0, rect.bottom() - 18.0),
            egui::Align2::LEFT_BOTTOM,
            format!("SEL: {}", sel.node_name),
            egui::FontId::monospace(10.0),
            egui::Color32::from_rgb(0xe5, 0x7a, 0x33),
        );
    }
}

/// Intersect the camera ray with all meshes. Returns the hit node id.
pub fn pick_mesh(
    meshes: &[WorldMesh],
    camera: &Camera,
    click: [f32; 2],
    rect: egui::Rect,
) -> Option<u32> {
    let eye = camera.eye();
    let dir = camera.ray_from_screen(click, rect);
    let mut best: Option<(f32, u32)> = None;
    for m in meshes {
        for tri in &m.tris {
            let a = m.verts[tri[0] as usize];
            let b = m.verts[tri[1] as usize];
            let c = m.verts[tri[2] as usize];
            if let Some(t) = ray_triangle_t(eye, dir, a, b, c) {
                let t = t;
                if t <= 0.0 {
                    continue;
                }
                match best {
                    Some((best_t, _)) if best_t <= t => continue,
                    _ => best = Some((t, m.node_id)),
                }
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Möller–Trumbore ray-triangle intersection.
/// Returns the parametric distance along the ray (world units).
fn ray_triangle_t(origin: [f32; 3], dir: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Option<f32> {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let p = cross(dir, ac);
    let det = dot(ab, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = [origin[0] - a[0], origin[1] - a[1], origin[2] - a[2]];
    let u = dot(tvec, p) * inv_det;
    if u < 0.0 || u > 1.0 {
        return None;
    }
    let q = cross(tvec, ab);
    let v = dot(dir, q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(ac, q) * inv_det;
    Some(t)
}
