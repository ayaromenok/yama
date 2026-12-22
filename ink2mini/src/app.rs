//! yaMA — yet another Maya Application.
//!
//! A small Maya-style desktop app: a 3D viewport (software rendering) with
//! standard Maya mouse navigation, a right panel with a command window
//! (terminal) and a log window below it, menus/toolbar on top and a status
//! bar at the bottom. The 3D view is driven by the yaMEL scene.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use eframe::egui;

use crate::geometry::{build_scene_meshes, scene_bounds, WorldMesh};
use crate::render::{frame_camera_to_bounds, Camera, RenderOpts, render_viewport, pick_mesh};
use crate::repl::Terminal;

// ────────── logs ──────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: LogLevel,
    pub text: String,
}

fn log_color(level: LogLevel) -> egui::Color32 {
    match level {
        LogLevel::Error => egui::Color32::from_rgb(0xf0, 0x6e, 0x6e),
        LogLevel::Warn => egui::Color32::from_rgb(0xe8, 0xc5, 0x5e),
        LogLevel::Info => egui::Color32::from_rgb(0x8f, 0x95, 0xa3),
    }
}

fn resolve_color(line: &str) -> egui::Color32 {
    if line.starts_with('✗') {
        egui::Color32::from_rgb(0xf0, 0x6e, 0x6e)
    } else if line.starts_with('✓') {
        egui::Color32::from_rgb(0x6e, 0xd0, 0x6e)
    } else if line.starts_with("yAMA>") {
        egui::Color32::from_rgb(0xf0, 0xd5, 0x8a)
    } else if line.contains("waiting for") {
        egui::Color32::from_rgb(0x9a, 0x9f, 0xaa)
    } else {
        egui::Color32::from_rgb(0x8f, 0x95, 0xa3)
    }
}

/// The yaMA application state.
pub struct YamaApp {
    pub term: Terminal,
    pub camera: Camera,
    pub show_grid: bool,
    pub show_axes: bool,
    pub selection: Option<u32>,
    pub command_lines: VecDeque<String>,
    pub log_lines: VecDeque<LogEntry>,
    pub input_buf: String,
    pub scene_name: String,
    pub scene_path: Option<PathBuf>,
    pub mesh_cache: Vec<WorldMesh>,
    pub close_requested: bool,
    pub grid_extent: f32,
    pub grid_step: f32,
}

/// Resolve the default test scene (simple_shpere.ma) from a few candidate roots.
pub fn default_scene_path() -> PathBuf {
    let candidates = [
        PathBuf::from("data/samples/simple_shpere.ma"),
        PathBuf::from("../data/samples/simple_shpere.ma"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/samples/simple_shpere.ma"),
    ];
    for c in candidates {
        if c.exists() {
            return c;
        }
    }
    PathBuf::from("data/samples/simple_shpere.ma")
}

impl YamaApp {
    pub fn new(scene_path: Option<PathBuf>) -> Self {
        let mut app = YamaApp {
            term: Terminal::new(),
            camera: Camera::default(),
            show_grid: true,
            show_axes: true,
            selection: None,
            command_lines: VecDeque::new(),
            log_lines: VecDeque::new(),
            input_buf: String::new(),
            scene_name: "(none)".to_string(),
            scene_path: None,
            mesh_cache: Vec::new(),
            close_requested: false,
            grid_extent: 6.0,
            grid_step: 1.0,
        };
        app.log(LogLevel::Info, "yaMA ready — yaMEL parser loaded");
        let path = scene_path.unwrap_or_else(default_scene_path);
        app.load_scene_file(&path, true);
        app
    }

    // ── logging helpers ──

    pub fn push_transcript(&mut self, line: &str) {
        self.command_lines.push_back(line.to_string());
        while self.command_lines.len() > 400 {
            self.command_lines.pop_front();
        }
    }

    pub fn log(&mut self, level: LogLevel, text: impl Into<String>) {
        let text = text.into();
        self.log_lines.push_back(LogEntry { level, text });
        while self.log_lines.len() > 200 {
            self.log_lines.pop_front();
        }
    }

    // ── scene management ──

    pub fn rebuild_meshes(&mut self) {
        self.mesh_cache = build_scene_meshes(&self.term.scene);
        if let Some((min, max)) = scene_bounds(&self.mesh_cache) {
            let extent = (max[0] - min[0]).max(max[2] - min[2]).max(0.5);
            self.grid_extent = extent * 1.6 + 1.0;
            self.grid_step = if extent < 2.0 { 0.5 } else { (extent / 3.0).max(0.5) };
        }
    }

    pub fn frame_all(&mut self) {
        if let Some((min, max)) = scene_bounds(&self.mesh_cache) {
            frame_camera_to_bounds(&mut self.camera, min, max);
        } else {
            self.reset_camera();
        }
    }

    pub fn reset_camera(&mut self) {
        self.camera = Camera::default();
        self.camera.pitch = 0.35;
        self.camera.yaw = 0.55;
        self.camera.target = [0.0, 0.0, 0.0];
        self.camera.radius = 6.0;
    }

    pub fn load_scene_file(&mut self, path: &Path, frame_camera: bool) {
        // Capture the loader's transcript so the command window shows it.
        let mut transcript = String::new();
        let result = self.term.load_file(path, &mut transcript);
        match result {
            Ok(errors) => {
                for line in transcript.lines() {
                    if !line.trim().is_empty() {
                        self.push_transcript(line);
                        if line.starts_with('✗') {
                            self.log(LogLevel::Error, line.trim_start_matches('✗').trim().to_string());
                        }
                    }
                }
                let fname = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "<file>".to_string());
                self.scene_path = Some(path.to_path_buf());
                self.scene_name = fname.clone();
                self.selection = None; // nodes were re-created; old selection is invalid
                if errors == 0 {
                    self.log(LogLevel::Info, format!("loaded {} — 0 errors", fname));
                } else {
                    self.log(LogLevel::Warn, format!("loaded {} — {} statement error(s)", fname, errors));
                }
                self.rebuild_meshes();
                if frame_camera {
                    self.frame_all();
                }
            }
            Err(e) => {
                self.log(LogLevel::Error, format!("cannot load scene: {}", e));
            }
        }
    }

    pub fn clear_scene(&mut self) {
        self.term = Terminal::new();
        self.selection = None;
        self.mesh_cache = Vec::new();
        self.scene_name = "(none)".to_string();
        self.scene_path = None;
        self.log(LogLevel::Info, "scene cleared");
        self.reset_camera();
    }

    // ── MEL command execution ──

    /// Execute one line of terminal input.
    pub fn submit_input(&mut self, line: &str) {
        let line = line.trim().to_string();
        if line.is_empty() {
            return;
        }
        self.push_transcript(&format!("yAMA> {}", line));

        if line.starts_with(':') {
            let mut out = String::new();
            let quit = self.term.handle_meta(&line, &mut out);
            for row in out.lines() {
                if !row.trim().is_empty() {
                    self.push_transcript(row);
                    if row.starts_with('✗') {
                        self.log(LogLevel::Error, row.trim_start_matches('✗').trim().to_string());
                    }
                }
            }
            // If a file was (re-)loaded, record it and frame the view.
            if line.trim().starts_with(":load") {
                let trimmed = line.trim().trim_start_matches(':').trim().to_string();
                let rest = trimmed
                    .splitn(2, char::is_whitespace)
                    .nth(1)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !rest.is_empty() {
                    self.scene_name = Path::new(&rest)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| rest.clone());
                    self.scene_path = Some(PathBuf::from(&rest));
                    self.rebuild_meshes();
                    self.frame_all();
                }
            }
            if quit {
                self.close_requested = true;
            }
            self.selection = None; // node ids may be stale
            self.rebuild_meshes();
            return;
        }

        // Multi-line buffering: push and drain.
        self.term.push_line(&line);
        let mut out = String::new();
        let consumed = self.term.drain_buffer(&mut out);
        for row in out.lines() {
            if !row.trim().is_empty() {
                self.push_transcript(row);
                if row.starts_with('✗') {
                    self.log(LogLevel::Error, row.trim_start_matches('✗').trim().to_string());
                }
            }
        }
        if !consumed {
            self.push_transcript("(waiting for ';')");
        }
        self.rebuild_meshes();
        // A node was likely created/renamed/deleted: verify selection.
        if let Some(id) = self.selection {
            if self.term.scene.find_by_id(id).is_none() {
                self.selection = None;
            }
        }
    }

    // ── camera ──

    fn pan_by(&mut self, delta: egui::Vec2) {
        let k = 0.0016 * self.camera.radius;
        let right = self.camera.right();
        let up = self.camera.up();
        let t = &mut self.camera.target;
        t[0] -= right[0] * delta.x * k - up[0] * delta.y * k;
        t[1] -= right[1] * delta.x * k - up[1] * delta.y * k;
        t[2] -= right[2] * delta.x * k - up[2] * delta.y * k;
    }

    fn orbit_by(&mut self, delta: egui::Vec2) {
        self.camera.yaw -= delta.x * 0.006;
        self.camera.pitch = (self.camera.pitch + delta.y * 0.006).clamp(-1.45, 1.45);
    }

    fn zoom_by(&mut self, scroll: f32) {
        let scale = 1.0 - scroll * 0.0012;
        self.camera.radius = (self.camera.radius * scale).clamp(0.25, 200.0);
    }

    fn dolly_by(&mut self, delta: egui::Vec2) {
        let scale = 1.0 + delta.y * 0.004;
        self.camera.radius = (self.camera.radius * scale).clamp(0.25, 200.0);
    }

    fn pick(&mut self, click: [f32; 2], rect: egui::Rect) {
        let hit = pick_mesh(&self.mesh_cache, &self.camera, click, rect);
        if let Some(id) = hit {
            self.selection = Some(id);
            if let Some(idx) = self.term.scene.find_by_id(id) {
                let name = self.term.scene.nodes[idx].name.clone();
                self.log(LogLevel::Info, format!("selected: {}", name));
            }
        } else {
            self.selection = None;
        }
    }

    // ── UI ──

    fn top_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut reload = false;
        let mut clear = false;
        let mut exit = false;
        let mut frame_all = false;
        let mut reset = false;
        let mut about = false;
        let mut shortcuts = false;

        // menu bar
        ui.horizontal_top(|ui| {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("yAMA")
                    .size(15.0)
                    .strong()
                    .color(egui::Color32::from_rgb(0xf2, 0xf2, 0xf5)),
            );
            ui.add_space(4.0);
            ui.separator();

            let filename = self.scene_name.clone();
            ui.menu_button("File", |ui| {
                if ui.button("Reload Test Scene").clicked() {
                    reload = true;
                }
                if ui.button("Clear Scene").clicked() {
                    clear = true;
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    exit = true;
                }
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("scene: {}", filename))
                        .size(9.0)
                        .italics()
                        .color(egui::Color32::from_rgb(0x6d, 0x72, 0x7d)),
                );
            });

            // View
            ui.menu_button("View", |ui| {
                if ui.button("Frame All").clicked() {
                    frame_all = true;
                }
                if ui.button("Reset View").clicked() {
                    reset = true;
                }
                let _ = ui.checkbox(&mut self.show_grid, "Show Grid");
                let _ = ui.checkbox(&mut self.show_axes, "Show Axes");
            });

            // Help
            ui.menu_button("Help", |ui| {
                if ui.button("Mouse Shortcuts").clicked() {
                    shortcuts = true;
                }
                if ui.button("About yaMA").clicked() {
                    about = true;
                }
            });
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sel = self.selection_label();
                ui.label(
                    egui::RichText::new(format!("sel: {}", sel))
                        .size(10.0)
                        .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
                );
            });

            ui.separator();
        });

        // toolbar
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if ui
                .add(egui::Button::new("🔄 Reload"))
                .on_hover_text("Reload the test scene")
                .clicked()
            {
                reload = true;
            }
            if ui
                .add(egui::Button::new(if self.show_grid { "▦ Grid" } else { "▢ Grid" }))
                .on_hover_text("Toggle the grid")
                .clicked()
            {
                self.show_grid = !self.show_grid;
            }
            if ui
                .add(egui::Button::new("⌂ Frame All"))
                .on_hover_text("Frame all meshes")
                .clicked()
            {
                frame_all = true;
            }
            if ui
                .add(egui::Button::new("⟲ Reset"))
                .on_hover_text("Reset the camera view")
                .clicked()
            {
                reset = true;
            }
            if ui
                .add(egui::Button::new("✕ Clear"))
                .on_hover_text("Clear the scene (reset the terminal)")
                .clicked()
            {
                clear = true;
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("nodes: {}", self.term.scene.nodes.len()))
                    .size(10.0)
                    .monospace()
                    .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
            );
        });
        ui.separator();

        if reload {
            self.load_scene_file(&default_scene_path(), true);
        }
        if clear {
            self.clear_scene();
        }
        if frame_all {
            self.frame_all();
        }
        if reset {
            self.reset_camera();
        }
        if exit {
            self.close_requested = true;
        }
        if about {
            show_about_window(ctx);
        }
        if shortcuts {
            show_shortcuts_window(ctx);
        }
    }

    fn selection_label(&self) -> String {
        match self.selection {
            Some(id) => match self.term.scene.find_by_id(id) {
                Some(idx) => self.term.scene.nodes[idx].name.clone(),
                None => "?".to_string(),
            },
            None => "(none)".to_string(),
        }
    }

    /// Bottom panel: status bar.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(if self.scene_name == "(none)" {
                    "scene: (empty)".to_string()
                } else {
                    format!("scene: {}", self.scene_name)
                })
                .size(10.0)
                .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(format!("nodes: {}", self.term.scene.nodes.len()))
                    .size(10.0)
                    .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(format!("sel: {}", self.selection_label()))
                    .size(10.0)
                    .color(egui::Color32::from_rgb(0xc0, 0xc5, 0xcf)),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(format!("units: {}", self.term.scene.units))
                    .size(10.0)
                    .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "yaw {:.0}°  pitch {:.0}°  dist {:.1}",
                        self.camera.yaw.to_degrees(),
                        self.camera.pitch.to_degrees(),
                        self.camera.radius
                    ))
                    .size(10.0)
                    .monospace()
                    .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(if self.show_grid { "grid: on" } else { "grid: off" })
                        .size(10.0)
                        .color(egui::Color32::from_rgb(0x8a, 0x8f, 0x99)),
                );
            });
        });
    }

    /// Right panel: command window (top) + log window (bottom).
    fn right_panel(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            // ── command window ──
            let avail_height = ui.available_height();
            let cmd_h = (avail_height * 0.62).max(150.0);

            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("COMMAND WINDOW — MEL")
                    .size(10.0)
                    .strong()
                    .color(egui::Color32::from_rgb(0x9a, 0x9f, 0xaa)),
            );

            // transcript
            let output_h = (cmd_h - 40.0).max(60.0);
            egui::ScrollArea::vertical()
                .max_height(output_h)
                .stick_to_bottom(true)
                .auto_shrink([true, false])
                .show(ui, |ui| {
                    for line in &self.command_lines {
                        let color = resolve_color(line);
                        ui.label(egui::RichText::new(line.clone()).monospace().size(10.0).color(color));
                    }
                });

            // input row
            let mut text = self.input_buf.clone();
            let resp = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .hint_text("MEL> e.g.  createNode polySphere -n \"sphere\";")
                    .desired_width(f32::INFINITY)
                    .frame(false),
            );
            self.input_buf = text;
            if resp.clicked() {
                resp.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if resp.has_focus() && enter {
                let line = self.input_buf.trim().to_string();
                self.input_buf.clear();
                if !line.is_empty() {
                    self.submit_input(&line);
                }
                resp.request_focus();
            }

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);

            // ── log window ──
            ui.label(
                egui::RichText::new("LOG")
                    .size(10.0)
                    .strong()
                    .color(egui::Color32::from_rgb(0x9a, 0x9f, 0xaa)),
            );
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([true, false])
                .show(ui, |ui| {
                    for entry in &self.log_lines {
                        ui.label(
                            egui::RichText::new(entry.text.clone())
                                .monospace()
                                .size(10.0)
                                .color(log_color(entry.level)),
                        );
                    }
                });
        });
    }

    /// Viewport panel.
    fn viewport_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect).clone();

        let grid_y = self.mesh_bounds_min_y() - 0.02;

        let opts = RenderOpts {
            show_grid: self.show_grid,
            show_axes: self.show_axes,
            keep_lighting: true,
        };
        render_viewport(
            &painter,
            rect,
            &self.mesh_cache,
            &self.camera,
            opts,
            self.selection,
            grid_y,
            self.grid_extent,
            self.grid_step,
        );

        // ---- mouse navigation (standard Maya) ----
        let delta = response.drag_delta();
        let middle = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle));
        let primary = ui.input(|i| i.pointer.primary_down());
        let secondary = ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
        let alt = ui.input(|i| i.modifiers.alt);
        let ctrl = ui.input(|i| i.modifiers.ctrl);

        if response.dragged() && middle {
            if ctrl {
                self.pan_by(delta);
            } else {
                self.orbit_by(delta);
            }
        } else if response.dragged() && alt && primary {
            self.dolly_by(delta); // Alt+Left: dolly
        } else if response.dragged() && alt && secondary {
            self.pan_by(delta); // Alt+Right: pan
        }

        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll != 0.0 {
            self.zoom_by(scroll);
        }

        if response.clicked() && !alt && !ctrl {
            if let Some(pos) = response.interact_pointer_pos() {
                self.pick([pos.x, pos.y], rect);
            }
        }

        // Try to keep window open unless closed by menu/terminal.
        let _ = ctx;
    }

    fn mesh_bounds_min_y(&self) -> f32 {
        match scene_bounds(&self.mesh_cache) {
            Some((min, _)) => min[1],
            None => -1.0,
        }
    }
}

// ────────── windows ──────────

fn show_about_window(ctx: &egui::Context) {
    let mut open = true;
    egui::Window::new("About yaMA")
        .open(&mut open)
        .default_size(egui::vec2(400.0, 160.0))
        .show(ctx, |ui| {
            ui.label("yAMA — yet another Maya Application");
            ui.label("A small Maya-style viewer built on the yaMEL parser in Rust.");
            ui.label("Test scene: data/samples/simple_shpere.ma");
            ui.separator();
            ui.label(egui::RichText::new("Rendering: software (no GPU needed).").italics());
        });
}

fn show_shortcuts_window(ctx: &egui::Context) {
    let mut open = true;
    egui::Window::new("Mouse Shortcuts")
        .open(&mut open)
        .default_size(egui::vec2(430.0, 210.0))
        .show(ctx, |ui| {
            ui.label("Turntable  — Middle mouse drag");
            ui.label("Pan        — Ctrl+Middle drag / Alt+Right drag");
            ui.label("Dolly      — Alt+Left drag / mouse wheel");
            ui.label("Select     — Left click (no modifier)");
            ui.separator();
            ui.label(egui::RichText::new("MEL commands: type in the command window and press Enter.").italics());
        });
}

fn dark_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(0x1b, 0x1b, 0x20);
    visuals.window_fill = egui::Color32::from_rgb(0x20, 0x20, 0x25);
    visuals.extreme_bg_color = egui::Color32::from_rgb(0x12, 0x12, 0x15);
    visuals.faint_bg_color = egui::Color32::from_rgb(0x24, 0x24, 0x2a);
    visuals.selection.bg_fill = egui::Color32::from_rgb(0x35, 0x3a, 0x45);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xf2, 0xf2, 0xf5));
    visuals
}

// ────────── eframe integration ──────────

fn app_frame() -> egui::Frame {
    egui::Frame::none()
}

impl eframe::App for YamaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top_panel")
            .frame(app_frame())
            .show(ctx, |ui| {
                self.top_panel(ui, ctx);
            });

        egui::TopBottomPanel::bottom("status_bar")
            .frame(app_frame())
            .show(ctx, |ui| {
                self.status_bar(ui);
            });

        egui::SidePanel::right("right_panel")
            .resizable(true)
            .width_range(egui::Rangef::new(280.0, 640.0))
            .default_width(420.0)
            .frame(app_frame())
            .show(ctx, |ui| {
                self.right_panel(ui);
            });

        egui::CentralPanel::default()
            .frame(app_frame())
            .show(ctx, |ui| {
                self.viewport_panel(ui, ctx);
            });

        if self.close_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Launch the GUI window. Blocks until the window is closed.
pub fn run_gui(scene_path: Option<PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("yaMA — yet another Maya Application")
            .with_inner_size(egui::vec2(1300.0, 840.0))
            .with_min_inner_size(egui::vec2(900.0, 620.0)),
        ..Default::default()
    };

    eframe::run_native(
        "yaMA",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(dark_visuals());
            let mut app = YamaApp::new(scene_path.clone());
            app.log(LogLevel::Info, "yaMA GUI ready");
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("failed to launch the GUI: {}", e))
}
