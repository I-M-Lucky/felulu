//! Drag and drop: inside the app, and files dropped in from other programs.
use crate::{Act, App};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Id, LayerId, Order, Stroke};
use std::path::{Path, PathBuf};

/// Makes a widget accept dragged files into `dir`, with an outline while hovering.
pub fn target(r: &egui::Response, dir: &Path, acts: &mut Vec<Act>) {
    if r.dnd_hover_payload::<Vec<PathBuf>>().is_some_and(|p| !p.iter().any(|s| s == dir)) {
        let blue = Color32::from_rgb(96, 180, 255);
        let painter = r.ctx.layer_painter(r.layer_id);
        painter.rect(r.rect, 6.0, blue.gamma_multiply(0.18), Stroke::new(1.5_f32, blue));
    }
    if let Some(p) = r.dnd_release_payload::<Vec<PathBuf>>() {
        acts.push(Act::Drop((*p).clone(), dir.to_path_buf()));
    }
}

/// As in Explorer: Shift moves, Ctrl copies, otherwise move on the same drive and copy across drives.
pub fn moves(ctx: &egui::Context, src: &[PathBuf], dir: &Path) -> bool {
    let keys = ctx.input(|i| i.modifiers);
    let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
    keys.shift || !keys.command && src.iter().all(|s| root(s) == root(dir))
}

impl App {
    /// Runs after all widgets: the label under the pointer and drops from outside.
    pub(crate) fn drag_and_drop(&mut self, ctx: &egui::Context) {
        let mut outside: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        // Our own files dragged out and straight back are not an import.
        if let Some((files, when)) = &self.dragged_out {
            if when.elapsed().as_secs() < 1 {
                outside.retain(|f| !files.iter().any(|d| d.file_name() == f.file_name()));
            }
        }
        let real = !self.tabs[self.tab].gallery && !self.tabs[self.tab].this_pc;
        if !outside.is_empty() && real {
            // Copy, so nothing disappears from where it came from.
            self.transfer(ctx, outside, self.dir(), false);
        }
        if real && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("incoming")));
            let at = ctx.screen_rect().center();
            painter.rect_filled(egui::Rect::from_center_size(at, vec2(220.0, 44.0)), 8.0, Color32::from_black_alpha(220));
            painter.text(at, Align2::CENTER_CENTER, "Drop to copy here", FontId::proportional(14.0), Color32::WHITE);
        }

        let Some(files) = egui::DragAndDrop::payload::<Vec<PathBuf>>(ctx) else { return };
        let Some(at) = ctx.pointer_interact_pos() else { return };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let label = match files.as_slice() {
            [one] => one.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            many => format!("{} items", many.len()),
        };
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("ghost")));
        let text = painter.layout_no_wrap(label, FontId::proportional(12.5), Color32::WHITE);
        let card = egui::Rect::from_min_size(at + vec2(14.0, 14.0), vec2(text.size().x + 46.0, 32.0));
        painter.rect_filled(card, 7.0, Color32::from_black_alpha(215));
        let icon = egui::Rect::from_min_size(card.min + vec2(7.0, 5.0), vec2(22.0, 22.0));
        // Never ask for a folder preview here: reading it can stop the folder from moving.
        if files[0].is_dir() || !self.thumbs.paint(&painter, icon, &files[0]) {
            let glyph = crate::theme::icon(&files[0], files[0].is_dir());
            painter.text(icon.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(17.0), Color32::WHITE);
        }
        painter.galley(card.min + vec2(36.0, (32.0 - text.size().y) / 2.0), text, Color32::WHITE);
    }
}

/// Once dragged files leave the window, Windows takes over so other programs can accept them.
#[cfg(windows)]
impl App {
    pub(crate) fn drag_out(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[repr(C)]
        struct Point { x: i32, y: i32 }
        #[repr(C)]
        struct Area { left: i32, top: i32, right: i32, bottom: i32 }
        #[link(name = "user32")]
        extern "system" {
            fn GetCursorPos(p: *mut Point) -> i32;
            fn GetWindowRect(window: isize, r: *mut Area) -> i32;
            fn GetAsyncKeyState(key: i32) -> i16;
            fn GetSystemMetrics(index: i32) -> i32;
            fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
        }

        if egui::DragAndDrop::payload::<Vec<PathBuf>>(ctx).is_none() {
            return;
        }
        // Keep watching even when the pointer is outside and sends no events.
        ctx.request_repaint();
        let Ok(RawWindowHandle::Win32(handle)) = frame.window_handle().map(|h| h.as_raw()) else { return };
        let window = handle.hwnd.get();
        let mut at = Point { x: 0, y: 0 };
        let mut area = Area { left: 0, top: 0, right: 0, bottom: 0 };
        let (held, outside) = unsafe {
            // Left-handed mice swap the buttons.
            let button = if GetSystemMetrics(23) != 0 { 0x02 } else { 0x01 };
            let found = GetCursorPos(&mut at) != 0 && GetWindowRect(window, &mut area) != 0;
            let outside = found && (at.x < area.left || at.x >= area.right || at.y < area.top || at.y >= area.bottom);
            (GetAsyncKeyState(button) < 0, outside)
        };
        if !held || !outside {
            return;
        }
        let Some(files) = egui::DragAndDrop::take_payload::<Vec<PathBuf>>(ctx) else { return };
        // Copy only, so another program can never remove the originals.
        let result = drag::start_drag(
            frame,
            drag::DragItem::Files((*files).clone()),
            drag::Image::Raw(vec![]),
            |_, _| {},
            drag::Options::default(),
        );
        if let Err(e) = result {
            self.status = format!("Could not drag out: {e}");
        }
        self.dragged_out = Some(((*files).clone(), std::time::Instant::now()));
        // Windows swallowed the button release, so deliver it ourselves.
        unsafe {
            PostMessageW(window, 0x0202, 0, -1);
        }
    }
}
