//! Tab, address, command, side and status bars. Everything is centred on a fixed grid.
use crate::{home, theme, Act, App, Ask, Tab, ViewMode};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Key, Layout, Rect, Sense};
use egui_phosphor::regular as ic;
use std::path::Path;

const INK: Color32 = Color32::from_rgb(236, 236, 241);
const BLUE: Color32 = Color32::from_rgb(96, 180, 255);

fn write(p: &egui::Painter, at: egui::Pos2, anchor: Align2, s: &str, size: f32, color: Color32) {
    p.text(at, anchor, s, FontId::proportional(size), color);
}

fn button(ui: &mut egui::Ui, size: egui::Vec2, icon: &str, on: bool, tip: &str) -> bool {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(size, sense);
    if on && resp.hovered() {
        ui.painter().rect_filled(r, 6.0, Color32::from_white_alpha(22));
    }
    write(ui.painter(), r.center(), Align2::CENTER_CENTER, icon, 17.0, if on { INK } else { Color32::from_white_alpha(70) });
    resp.on_hover_text(tip).clicked()
}

fn side_row(ui: &mut egui::Ui, on: bool, icon: &str, color: Color32, label: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if on || resp.hovered() {
        ui.painter().rect_filled(r, 6.0, Color32::from_white_alpha(if on { 34 } else { 16 }));
    }
    let p = ui.painter().with_clip_rect(r.shrink2(vec2(6.0, 0.0)));
    write(&p, pos2(r.left() + 22.0, r.center().y), Align2::CENTER_CENTER, icon, 17.0, color);
    write(&p, pos2(r.left() + 42.0, r.center().y), Align2::LEFT_CENTER, label, 13.0, INK);
    resp
}

fn title_of(t: &Tab) -> String {
    if t.gallery {
        "Gallery".into()
    } else if t.this_pc {
        "This PC".into()
    } else if t.dir == home() {
        "Home".into()
    } else {
        t.dir.file_name().map_or_else(|| t.dir.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

impl App {
    pub(crate) fn top_bars(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        let frame = egui::Frame::none().inner_margin(egui::Margin::symmetric(12.0, 8.0));
        egui::TopBottomPanel::top("top").frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 10.0);
            ui.horizontal(|ui| self.tab_bar(ctx, ui));
            ui.horizontal(|ui| self.address_bar(ctx, ui, acts));
            ui.horizontal(|ui| self.command_bar(ui, acts));
        });
    }

    fn tab_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        use egui::ViewportCommand as Cmd;
        let width = ((ui.available_width() - 240.0) / self.tabs.len() as f32).clamp(64.0, 230.0);
        let (mut switch, mut close) = (None, None);
        for (n, t) in self.tabs.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
            // Hovering a tab with files opens it, so they can be dropped anywhere inside.
            if n != self.tab && resp.dnd_hover_payload::<Vec<std::path::PathBuf>>().is_some() {
                switch = Some(n);
            }
            let x = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), vec2(22.0, 22.0));
            let shut = ui.interact(x, ui.id().with(("close-tab", n)), Sense::click());
            if n == self.tab || resp.hovered() {
                ui.painter().rect_filled(r, 8.0, Color32::from_white_alpha(if n == self.tab { 30 } else { 14 }));
            }
            write(ui.painter(), pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, ic::FOLDER, 16.0, BLUE);
            let clip = Rect::from_min_max(r.min + vec2(36.0, 0.0), pos2(x.left() - 4.0, r.bottom()));
            write(&ui.painter().with_clip_rect(clip), clip.left_center(), Align2::LEFT_CENTER, &title_of(t), 13.0, INK);
            if self.tabs.len() > 1 {
                write(ui.painter(), x.center(), Align2::CENTER_CENTER, ic::X, 12.0, INK);
                if shut.clicked() {
                    close = Some(n);
                }
            }
            if resp.clicked() && close.is_none() {
                switch = Some(n);
            }
        }
        if button(ui, vec2(34.0, 34.0), ic::PLUS, true, "New tab") {
            let t = &self.tabs[self.tab];
            let new = Tab { dir: t.dir.clone(), gallery: t.gallery, this_pc: t.this_pc, back: vec![], fwd: vec![] };
            self.tabs.push(new);
            switch = Some(self.tabs.len() - 1);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            let size = vec2(44.0, 32.0);
            if button(ui, size, ic::X, true, "Close") {
                ctx.send_viewport_cmd(Cmd::Close);
            }
            if button(ui, size, ic::SQUARE, true, "Maximize") {
                ctx.send_viewport_cmd(Cmd::Maximized(!max));
            }
            if button(ui, size, ic::MINUS, true, "Minimize") {
                ctx.send_viewport_cmd(Cmd::Minimized(true));
            }
            let bar = ui.allocate_response(vec2(ui.available_width(), 34.0), Sense::click_and_drag());
            if bar.double_clicked() {
                ctx.send_viewport_cmd(Cmd::Maximized(!max));
            } else if bar.drag_started() {
                ctx.send_viewport_cmd(Cmd::StartDrag);
            }
        });
        if let Some(n) = close {
            self.tabs.remove(n);
            let next = if n < self.tab { self.tab - 1 } else { self.tab };
            switch = Some(next.min(self.tabs.len() - 1));
        }
        if let Some(n) = switch {
            self.tab = n;
            self.sel.clear();
            self.query.clear();
            self.load();
        }
    }

    fn address_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let virtual_page = self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc;
        let size = vec2(36.0, 34.0);
        for (icon, tip, act, on) in [
            (ic::ARROW_LEFT, "Back", Act::Back, !self.tabs[self.tab].back.is_empty()),
            (ic::ARROW_RIGHT, "Forward", Act::Fwd, !self.tabs[self.tab].fwd.is_empty()),
            (ic::ARROW_UP, "Up", if virtual_page { Act::Back } else { Act::Up }, true),
            (ic::ARROW_CLOCKWISE, "Refresh", Act::Refresh, true),
        ] {
            if button(ui, size, icon, on, tip) {
                acts.push(act);
            }
        }
        ui.add_space(6.0);
        let search = (ui.available_width() * 0.28).clamp(180.0, 300.0);
        let width = ui.available_width() - search - 10.0;
        let (bar, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
        ui.painter().rect_filled(bar, 6.0, theme::field());
        let inside = egui::UiBuilder::new().max_rect(bar.shrink2(vec2(8.0, 0.0))).layout(Layout::left_to_right(Align::Center));
        // A detached child, so the breadcrumbs cannot move where the search box starts.
        (|ui: &mut egui::Ui| {
            if self.editing {
                let edit = egui::TextEdit::singleline(&mut self.path).frame(false).vertical_align(Align::Center);
                let r = ui.add_sized(ui.available_size(), edit);
                if r.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        acts.push(Act::Go(self.path.clone().into()));
                    }
                    self.editing = false;
                } else {
                    r.request_focus();
                }
                return;
            }
            egui::ScrollArea::horizontal().id_salt("breadcrumbs").stick_to_right(true).show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if button(ui, vec2(30.0, 26.0), ic::MONITOR, true, "Edit path") && !virtual_page {
                        self.editing = true;
                        self.path = self.dir().display().to_string();
                    }
                    ui.label(ic::CARET_RIGHT);
                    if virtual_page {
                        ui.label(title_of(&self.tabs[self.tab]));
                        return;
                    }
                    let dir = self.dir();
                    let mut parts: Vec<&Path> = dir.ancestors().collect();
                    parts.reverse();
                    for part in parts {
                        let name = part.file_name().map_or_else(|| part.display().to_string(), |n| n.to_string_lossy().into_owned());
                        let crumb = ui.button(name);
                        crate::dnd::target(&crumb, part, acts);
                        if crumb.clicked() {
                            acts.push(Act::Go(part.to_path_buf()));
                        }
                        ui.label(ic::CARET_RIGHT);
                    }
                });
            });
        })(&mut ui.new_child(inside));
        ui.add_space(4.0);
        let (field, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        ui.painter().rect_filled(field, 6.0, theme::field());
        write(ui.painter(), pos2(field.right() - 18.0, field.center().y), Align2::CENTER_CENTER, ic::MAGNIFYING_GLASS, 15.0, INK);
        let hint = format!("Search {}", title_of(&self.tabs[self.tab]));
        let edit = egui::TextEdit::singleline(&mut self.query).frame(false).vertical_align(Align::Center).hint_text(hint);
        let area = Rect::from_min_max(field.min + vec2(12.0, 0.0), field.max - vec2(34.0, 0.0));
        let s = ui.put(area, edit.min_size(area.size()));
        if s.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.start_search(ctx);
        }
    }

    fn command_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        ui.set_height(34.0);
        ui.spacing_mut().button_padding = vec2(12.0, 7.0);
        ui.spacing_mut().interact_size.y = 34.0;
        ui.menu_button(format!("{}  New  {}", ic::PLUS_CIRCLE, ic::CARET_DOWN), |ui| {
            for (l, k) in [("Folder", Ask::Folder), ("File", Ask::File)] {
                if ui.button(l).clicked() {
                    acts.push(Act::Ask(k));
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        let any = !self.sel.is_empty();
        let real = !self.tabs[self.tab].gallery && !self.tabs[self.tab].this_pc;
        for (icon, tip, a, on) in [
            (ic::SCISSORS, "Cut", Act::Copy(true), any),
            (ic::COPY, "Copy", Act::Copy(false), any),
            (ic::CLIPBOARD, "Paste", Act::Paste, real),
            (ic::TEXTBOX, "Rename", Act::Ask(Ask::Rename), any),
            (ic::TRASH, "Delete", Act::Ask(Ask::Delete), any),
        ] {
            if button(ui, vec2(40.0, 34.0), icon, on, tip) {
                acts.push(a);
            }
        }
        ui.separator();
        ui.menu_button(format!("{}  Sort  {}", ic::ARROWS_DOWN_UP, ic::CARET_DOWN), |ui| self.sort_menu(ui));
        ui.menu_button(format!("{}  View  {}", ic::LIST, ic::CARET_DOWN), |ui| self.view_menu(ui));
        ui.menu_button(ic::DOTS_THREE, |ui| {
            if ui.button("Undo").clicked() {
                acts.push(Act::Undo);
                ui.close_menu();
            }
            if ui.button("Theme").clicked() {
                self.themes = Some(theme::current());
                ui.close_menu();
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.selectable_label(self.details, format!("{}  Details", ic::SIDEBAR_SIMPLE)).clicked() {
                self.details = !self.details;
            }
        });
    }

    pub(crate) fn side_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let (gallery, this_pc, dir) = (self.tabs[self.tab].gallery, self.tabs[self.tab].this_pc, self.dir());
            let real = !gallery && !this_pc;
            if side_row(ui, real && dir == home(), ic::HOUSE, Color32::from_rgb(255, 160, 90), "Home").clicked() {
                acts.push(Act::Go(home()));
            }
            if side_row(ui, gallery, ic::IMAGES, BLUE, "Gallery").clicked() {
                acts.push(Act::Gallery);
            }
            ui.separator();
            for p in self.places.iter().skip(1) {
                let name = p.file_name().map_or_else(|| p.display().to_string(), |s| s.to_string_lossy().into_owned());
                let color = match name.as_str() {
                    "Downloads" => Color32::from_rgb(60, 210, 160),
                    "Music" => Color32::from_rgb(255, 130, 130),
                    "Videos" => Color32::from_rgb(180, 140, 255),
                    _ => BLUE,
                };
                let r = side_row(ui, real && *p == dir, theme::place_icon(p), color, &name);
                crate::dnd::target(&r, p, acts);
                if r.clicked() {
                    acts.push(Act::Go(p.clone()));
                }
            }
            ui.separator();
            if side_row(ui, this_pc, ic::DESKTOP, BLUE, "This PC").clicked() {
                acts.push(Act::ThisPc);
            }
        });
    }

    /// The two view switches at the right of the status bar.
    pub(crate) fn view_switch(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (mode, icon, tip) in [(ViewMode::LargeIcons, ic::SQUARES_FOUR, "Large icons"), (ViewMode::Details, ic::ROWS, "Details")] {
                if button(ui, vec2(28.0, 24.0), icon, true, tip) {
                    self.view = mode;
                }
            }
        });
    }
}
