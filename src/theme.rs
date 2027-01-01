//! Sumi ink and washi paper.
use eframe::egui::{self, Color32, Rounding, Stroke, Theme};
use egui_phosphor::regular as ic;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Segoe UI, as in Explorer.
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(bytes));
        if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            f.insert(0, "segoe".into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |s| {
        let ink = Color32::from_rgb(232, 232, 238);
        let shade = |a: u8| Color32::from_black_alpha(a);
        let v = &mut s.visuals;
        v.override_text_color = Some(ink);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgba_unmultiplied(25, 25, 30, 225);
        v.window_stroke = Stroke::new(1.0_f32, shade(60));
        v.window_rounding = Rounding::same(10.0);
        v.menu_rounding = Rounding::same(8.0);
        v.extreme_bg_color = field();
        v.selection.bg_fill = shade(30);
        v.selection.stroke = Stroke::new(1.0_f32, ink);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, shade(22));
        w.noninteractive.rounding = Rounding::same(8.0);
        for (state, a) in [
            (&mut w.inactive, 0),
            (&mut w.hovered, 20),
            (&mut w.active, 40),
            (&mut w.open, 30),
        ] {
            state.weak_bg_fill = shade(a);
            state.bg_fill = shade(a.max(20));
            state.bg_stroke = Stroke::NONE;
            state.rounding = Rounding::same(6.0);
        }
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.window_margin = egui::Margin::same(18.0);
        s.spacing.menu_margin = egui::Margin::same(8.0);
    });
}

/// Fill for the path and search boxes.
pub fn field() -> Color32 {
    Color32::from_rgba_unmultiplied(34, 34, 40, 210)
}

const NAMES: [&str; 6] = ["Current", "Clear", "Deep frost", "Smoked", "Fluted", "Sandblasted"];
/// How much dark tint each style paints over the window.
const TINT: [u8; 6] = [105, 120, 90, 200, 105, 115];
static STYLE: AtomicUsize = AtomicUsize::new(0);

pub fn current() -> usize {
    STYLE.load(Relaxed)
}

fn saved() -> std::path::PathBuf {
    std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, Into::into).join("felulu-theme.txt")
}

pub fn load() {
    if let Some(n) = std::fs::read_to_string(saved()).ok().and_then(|s| s.trim().parse::<usize>().ok()) {
        STYLE.store(n.min(5), Relaxed);
    }
}

/// Sets the Windows blur behind the window to suit the style.
#[cfg(windows)]
pub fn glass<W: raw_window_handle::HasWindowHandle>(w: &W) -> Result<(), window_vibrancy::Error> {
    use window_vibrancy as wv;
    let _ = wv::clear_acrylic(w);
    let _ = wv::clear_mica(w);
    let acrylic = || wv::apply_acrylic(w, Some((15, 15, 19, 150)));
    match current() {
        1 => Ok(()),                                               // Clear: no blur
        2 => wv::apply_mica(w, Some(true)).or_else(|_| acrylic()), // Windows 11 only
        _ => acrylic(),
    }
}

pub fn backdrop(ctx: &egui::Context) {
    let style = current();
    let alpha = if cfg!(windows) { TINT[style] } else { 255 };
    let painter = ctx.layer_painter(egui::LayerId::background());
    let all = ctx.screen_rect();
    painter.rect_filled(all, 10.0, Color32::from_rgba_unmultiplied(15, 15, 19, alpha));
    if style == 4 {
        // Ribs: a soft light edge, then a soft shadow.
        let stops = [(0.0, Color32::TRANSPARENT), (7.0, Color32::from_white_alpha(20)), (14.0, Color32::from_black_alpha(45)), (18.0, Color32::TRANSPARENT)];
        let mut mesh = egui::Mesh::default();
        let mut x = all.left();
        while x < all.right() {
            for pair in stops.windows(2) {
                let n = mesh.vertices.len() as u32;
                for (dx, c) in pair {
                    mesh.colored_vertex(egui::pos2(x + dx, all.top()), *c);
                    mesh.colored_vertex(egui::pos2(x + dx, all.bottom()), *c);
                }
                mesh.add_triangle(n, n + 1, n + 2);
                mesh.add_triangle(n + 1, n + 2, n + 3);
            }
            x += 18.0;
        }
        painter.add(mesh);
    } else if style == 5 {
        let id = egui::Id::new("grain");
        let grain: egui::TextureHandle = ctx.data(|d| d.get_temp(id)).unwrap_or_else(|| {
            let mut seed = 0x2545_f491_u32;
            let pixels = (0..256 * 256)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let a = (seed >> 8) as u8 % 22;
                    if seed & 1 == 0 { Color32::from_white_alpha(a) } else { Color32::from_black_alpha(a) }
                })
                .collect();
            let t = ctx.load_texture("grain", egui::ColorImage { size: [256, 256], pixels }, egui::TextureOptions::NEAREST_REPEAT);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
        let tiles = all.size() * ctx.pixels_per_point() / 256.0;
        painter.image(grain.id(), all, egui::Rect::from_min_size(egui::Pos2::ZERO, tiles), Color32::WHITE);
    }
}

impl crate::App {
    /// Six slices; hovering previews a style, clicking keeps it.
    pub(crate) fn theme_wheel(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(before) = self.themes else { return };
        let all = ctx.screen_rect();
        let mid = all.center();
        let was = current();
        let mut pick = before;
        let mut done = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Area::new("themes".into()).order(egui::Order::Foreground).fixed_pos(all.min).show(ctx, |ui| {
            let resp = ui.allocate_response(all.size(), egui::Sense::click());
            let hit = resp.hover_pos().and_then(|p| {
                let d = p - mid;
                let turn = (d.y.atan2(d.x) / TAU + 0.25 + 1.0 / 12.0).rem_euclid(1.0);
                (58.0..=170.0).contains(&d.length()).then_some((turn * 6.0) as usize % 6)
            });
            for (n, name) in NAMES.iter().enumerate() {
                let middle = n as f32 / 6.0 * TAU - TAU / 4.0;
                let fill = if hit == Some(n) {
                    Color32::from_rgba_unmultiplied(80, 80, 88, 245)
                } else if before == n {
                    Color32::from_rgba_unmultiplied(55, 55, 62, 240)
                } else {
                    Color32::from_rgba_unmultiplied(25, 25, 30, 230)
                };
                let mut mesh = egui::Mesh::default();
                for k in 0..=12 {
                    let a = middle + (k as f32 / 12.0 - 0.5) * (TAU / 6.0 - 0.04);
                    let dir = egui::vec2(a.cos(), a.sin());
                    mesh.colored_vertex(mid + dir * 58.0, fill);
                    mesh.colored_vertex(mid + dir * 170.0, fill);
                    if k > 0 {
                        let v = k * 2;
                        mesh.add_triangle(v - 2, v - 1, v);
                        mesh.add_triangle(v - 1, v, v + 1);
                    }
                }
                ui.painter().add(mesh);
                let at = mid + egui::vec2(middle.cos(), middle.sin()) * 114.0;
                ui.painter().text(at, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(13.0), Color32::from_rgb(232, 232, 238));
            }
            pick = hit.unwrap_or(before);
            if resp.clicked() {
                done = true;
            }
        });
        if done {
            // A click off the slices, or Esc, keeps the old style.
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                pick = before;
            }
            self.themes = None;
            let _ = std::fs::write(saved(), pick.to_string());
        }
        STYLE.store(pick, Relaxed);
        if pick != was {
            #[cfg(windows)]
            let _ = glass(frame);
            #[cfg(not(windows))]
            let _ = frame;
            ctx.request_repaint();
        }
    }
}

pub fn icon(path: &Path, dir: bool) -> &'static str {
    if dir {
        return ic::FOLDER;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "gif" | "webp" | "bmp" | "tif" | "tiff"
        | "ico" | "heic" | "heif" | "avif" | "jxl" | "raw" | "dng" | "cr2" | "cr3" | "nef"
        | "arw" | "orf" | "rw2" | "raf" | "pef" | "srw" => ic::IMAGE,
        "mp3" | "wav" | "flac" => ic::MUSIC_NOTE,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "3g2" | "mpeg"
        | "mpg" | "ts" | "mts" | "m2ts" | "m2v" | "vob" | "ogv" | "mxf" | "asf" | "rm" | "rmvb"
        | "divx" | "f4v" => ic::FILM_STRIP,
        "zip" | "7z" | "rar" | "gz" => ic::FILE_ZIP,
        "rs" | "py" | "js" | "html" | "css" | "toml" | "json" => ic::FILE_CODE,
        "txt" | "md" | "pdf" | "docx" => ic::FILE_TEXT,
        _ => ic::FILE,
    }
}

pub fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "mp4"
                | "mkv"
                | "mov"
                | "avi"
                | "wmv"
                | "flv"
                | "webm"
                | "m4v"
                | "3gp"
                | "3g2"
                | "mpeg"
                | "mpg"
                | "ts"
                | "mts"
                | "m2ts"
                | "m2v"
                | "vob"
                | "ogv"
                | "mxf"
                | "asf"
                | "rm"
                | "rmvb"
                | "divx"
                | "f4v"
        )
    })
}

pub fn place_icon(p: &Path) -> &'static str {
    match p.file_name().and_then(|n| n.to_str()) {
        Some("Desktop") => ic::DESKTOP,
        Some("Documents") => ic::FILES,
        Some("Downloads") => ic::DOWNLOAD_SIMPLE,
        Some("Pictures") => ic::IMAGES,
        _ if p.parent().is_none() => ic::HARD_DRIVE,
        _ => ic::HOUSE,
    }
}
