//! Headless smoke tests for the GUI-side logic (no window needed):
//! scene loading into meshes, camera framing and ray picking.

use yamel::app::YamaApp;
use yamel::geometry::{build_scene_meshes, scene_bounds};
use yamel::render::{pick_mesh, Camera};

fn viewport() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 600.0))
}

#[test]
fn default_scene_builds_one_sphere_mesh() {
    let app = YamaApp::new(None);
    assert_eq!(app.scene_name, "simple_shpere.ma");
    assert!(!app.mesh_cache.is_empty(), "expected at least one mesh");
    let mesh = &app.mesh_cache[0];
    assert_eq!(mesh.node_name, "pSphereShape1");
    assert!(mesh.tris.len() > 100, "sphere should have many triangles");
    assert_eq!(mesh.verts.len(), mesh.normals.len());

    // Bounds: unit sphere centered at origin.
    let (min, max) = scene_bounds(&app.mesh_cache).unwrap();
    let shrink = 0.01;
    assert!((min[0] + 1.0).abs() < shrink, "min.x should be -1, got {}", min[0]);
    assert!((max[0] - 1.0).abs() < shrink, "max.x should be 1, got {}", max[0]);
    assert!((min[2] + 1.0).abs() < shrink);
    assert!((max[2] - 1.0).abs() < shrink);
}

#[test]
fn camera_frames_bounds_and_picks_sphere_at_center() {
    let mut app = YamaApp::new(None);
    let _ = app.mesh_cache.clone(); // already framed by the loader
    let click = [400.0, 300.0];
    let id = pick_mesh(&app.mesh_cache, &app.camera, click, viewport());
    assert!(id.is_some(), "center of the viewport should hit the sphere");
    assert!(app.term.scene.find_by_id(id.unwrap()).is_some());
}

#[test]
fn pick_returns_none_away_from_sphere() {
    let app = YamaApp::new(None);
    // Click far away from the sphere (corner of the viewport).
    let click = [5.0, 5.0];
    let id = pick_mesh(&app.mesh_cache, &app.camera, click, viewport());
    assert!(id.is_none(), "corner click should miss the sphere");
}

#[test]
fn world_transform_drives_bounds_when_repositioned() {
    // Simulate moving the pSphere transform + rebuilding meshes so the
    // world-space mesh follows the parent transform.
    use yamel::repl::Terminal;
    let mut term = Terminal::new();
    let path = PathBuf::from("../data/samples/simple_shpere.ma");
    {
        let mut transcript = String::new();
        let errors = term
            .load_file(&path, &mut transcript)
            .expect("load failed");
        assert_eq!(errors, 0);
    }
    term.push_line("setAttr \"pSphere1.t\" 0 4 0;");
    let mut transcript = String::new();
    let consumed = term.drain_buffer(&mut transcript);
    assert!(consumed, "setAttr statement should be consumed");
    let meshes = build_scene_meshes(&term.scene);
    let (min, max) = scene_bounds(&meshes).unwrap();
    // Sphere stays radius 1 but is now centered at y=4.
    assert!(
        (min[1] - 3.0).abs() < 0.05,
        "min.y should be ~3 (4-1), got {}",
        min[1]
    );
    assert!(
        (max[1] - 5.0).abs() < 0.05,
        "max.y should be ~5 (4+1), got {}",
        max[1]
    );
}

use std::path::PathBuf;
