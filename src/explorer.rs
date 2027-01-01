//! Explorer behaviours: edge resizing, Sort and View menus, Properties.
use crate::{column_label, fs_ops, modified_text, size_text, Act, App, Ask, Column, GroupBy, Sort, ViewMode};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon as Cur, FontId, ResizeDirection as Dir, Sense};
use egui_phosphor::regular as ic;
use std::{fs, path::PathBuf, sync::mpsc};

/// Resize from any edge or corner of the borderless window.
pub fn resize_edges(ctx: &egui::Context) {
    let (at, pressed, max) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.viewport().maximized.unwrap_or(false)));
    let (Some(p), false) = (at, max) else { return };
    let s = ctx.screen_rect();
    let near = |d: f32, other: bool| d < if other { 14.0 } else { 6.0 };
    let side = p.x - s.left() < 14.0 || s.right() - p.x < 14.0;
    let cap = p.y - s.top() < 14.0 || s.bottom() - p.y < 14.0;
    let (w, e) = (near(p.x - s.left(), cap), near(s.right() - p.x, cap));
    let (n, so) = (near(p.y - s.top(), side), near(s.bottom() - p.y, side));
    let (dir, cursor) = match (n, so, w, e) {
        (true, _, true, _) => (Dir::NorthWest, Cur::ResizeNwSe),
        (true, _, _, true) => (Dir::NorthEast, Cur::ResizeNeSw),
        (_, true, true, _) => (Dir::SouthWest, Cur::ResizeNeSw),
        (_, true, _, true) => (Dir::SouthEast, Cur::ResizeNwSe),
        (true, ..) => (Dir::North, Cur::ResizeVertical),
        (_, true, ..) => (Dir::South, Cur::ResizeVertical),
        (_, _, true, _) => (Dir::West, Cur::ResizeHorizontal),
        (_, _, _, true) => (Dir::East, Cur::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// One aligned menu row: tick, icon, label.
fn row(ui: &mut egui::Ui, on: bool, icon: &str, label: &str) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(230.0, 30.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(r, 5.0, Color32::from_white_alpha(22));
    }
    let tick = if on { ic::CHECK } else { "" };
    for (x, text, size) in [(10.0, tick, 14.0), (36.0, icon, 16.0), (62.0, label, 13.5)] {
        ui.painter().text(pos2(r.left() + x, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(size), Color32::from_rgb(232, 232, 238));
    }
    response.clicked()
}

impl App {
    fn sort_by(&mut self, sort: Sort, desc: bool) {
        self.sort = sort;
        self.desc = desc;
        self.arrange();
    }

    pub(crate) fn sort_menu(&mut self, ui: &mut egui::Ui) {
        let pick = |app: &mut App, ui: &mut egui::Ui, list: &[(Sort, &str)]| {
            for &(s, label) in list {
                if row(ui, app.sort == s, "", label) {
                    app.sort_by(s, app.desc);
                    ui.close_menu();
                }
            }
        };
        pick(self, ui, &[(Sort::Name, "Name"), (Sort::Date, "Date modified"), (Sort::Type, "Type"), (Sort::Size, "Size")]);
        ui.menu_button("More", |ui| {
            pick(self, ui, &[(Sort::DateCreated, "Date created"), (Sort::DateAccessed, "Date accessed"), (Sort::Extension, "Extension")]);
        });
        ui.separator();
        for (desc, icon, label) in [(false, ic::SORT_ASCENDING, "Ascending"), (true, ic::SORT_DESCENDING, "Descending")] {
            if row(ui, self.desc == desc, icon, label) {
                self.sort_by(self.sort, desc);
                ui.close_menu();
            }
        }
        ui.separator();
        ui.menu_button("Group by", |ui| {
            for (g, label) in [(GroupBy::None, "(None)"), (GroupBy::Name, "Name"), (GroupBy::DateModified, "Date modified"), (GroupBy::Type, "Type"), (GroupBy::Size, "Size")] {
                if row(ui, self.group_by == g, "", label) {
                    self.group_by = g;
                    ui.close_menu();
                }
            }
        });
    }

    pub(crate) fn view_menu(&mut self, ui: &mut egui::Ui) {
        for (mode, icon, label) in [
            (ViewMode::ExtraLargeIcons, ic::SQUARE, "Extra large icons"),
            (ViewMode::LargeIcons, ic::SQUARE, "Large icons"),
            (ViewMode::MediumIcons, ic::SQUARES_FOUR, "Medium icons"),
            (ViewMode::SmallIcons, ic::DOTS_NINE, "Small icons"),
            (ViewMode::List, ic::LIST, "List"),
            (ViewMode::Details, ic::ROWS, "Details"),
            (ViewMode::Tiles, ic::GRID_FOUR, "Tiles"),
            (ViewMode::Content, ic::LIST_DASHES, "Content"),
        ] {
            if row(ui, self.view == mode, icon, label) {
                self.view = mode;
                ui.close_menu();
            }
        }
        ui.separator();
        ui.menu_button("Show", |ui| {
            for (flag, label) in [
                (&mut self.navigation, "Navigation pane"),
                (&mut self.details, "Details pane"),
                (&mut self.show_extensions, "File name extensions"),
                (&mut self.hidden, "Hidden items"),
            ] {
                if row(ui, *flag, "", label) {
                    *flag = !*flag;
                }
            }
        });
        ui.menu_button("Choose columns", |ui| {
            for c in [Column::DateModified, Column::Type, Column::Size, Column::DateCreated, Column::DateAccessed, Column::Extension] {
                if row(ui, self.columns.contains(&c), "", column_label(c)) {
                    match self.columns.iter().position(|x| *x == c) {
                        Some(i) => { self.columns.remove(i); }
                        None => self.columns.push(c),
                    }
                }
            }
        });
    }

    /// Right-click on empty space, as in Explorer.
    pub(crate) fn blank_menu(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        ui.menu_button("View", |ui| self.view_menu(ui));
        ui.menu_button("Sort by", |ui| self.sort_menu(ui));
        ui.separator();
        for (icon, label, act) in [
            (ic::FOLDER_PLUS, "New folder", Act::Ask(Ask::Folder)),
            (ic::FILE_PLUS, "New file", Act::Ask(Ask::File)),
            (ic::CLIPBOARD, "Paste", Act::Paste),
            (ic::ARROW_COUNTER_CLOCKWISE, "Undo", Act::Undo),
            (ic::ARROW_CLOCKWISE, "Refresh", Act::Refresh),
        ] {
            if row(ui, false, icon, label) {
                acts.push(act);
                ui.close_menu();
            }
        }
        if row(ui, false, ic::WRENCH, "Properties") {
            self.props = Some(Props::new(vec![self.dir()]));
            ui.close_menu();
        }
    }
}

pub struct Props {
    paths: Vec<PathBuf>,
    name: String,
    readonly: bool,
    hidden: bool,
    was: (bool, bool),
    details: bool,
    totals: Option<(u64, usize, usize)>,
    rx: mpsc::Receiver<(u64, usize, usize)>,
}

impl Props {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        let first = fs_ops::entry(paths[0].clone());
        let readonly = fs::metadata(&paths[0]).is_ok_and(|m| m.permissions().readonly());
        let (tx, rx) = mpsc::channel();
        let scan = paths.clone();
        std::thread::spawn(move || {
            let (mut bytes, mut files, mut folders) = (0, 0, 0);
            for p in &scan {
                for f in walkdir::WalkDir::new(p).into_iter().flatten() {
                    if f.file_type().is_file() {
                        files += 1;
                        bytes += f.metadata().map_or(0, |m| m.len());
                    } else if f.depth() > 0 {
                        folders += 1;
                    }
                }
            }
            let _ = tx.send((bytes, files, folders));
        });
        Props { name: first.name, readonly, hidden: first.hidden, was: (readonly, first.hidden), details: false, totals: None, rx, paths }
    }

    fn apply(&mut self) -> Result<(), String> {
        let path = self.paths[0].clone();
        let fail = |e: std::io::Error| e.to_string();
        if self.readonly != self.was.0 {
            let mut perm = fs::metadata(&path).map_err(fail)?.permissions();
            perm.set_readonly(self.readonly);
            fs::set_permissions(&path, perm).map_err(fail)?;
        }
        if cfg!(windows) && self.hidden != self.was.1 {
            let flag = if self.hidden { "+h" } else { "-h" };
            let mut c = std::process::Command::new("attrib");
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
            if !c.arg(flag).arg(&path).status().map_err(fail)?.success() {
                return Err("Could not change the Hidden attribute".into());
            }
        }
        self.was = (self.readonly, self.hidden);
        Ok(())
    }
}

fn field(ui: &mut egui::Ui, name: &str, value: impl Into<String>) {
    ui.label(egui::RichText::new(name).weak());
    ui.add(egui::Label::new(value.into()).wrap());
    ui.end_row();
}

impl App {
    pub(crate) fn show_props(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.props.take() else { return };
        if let Ok(t) = p.rx.try_recv() {
            p.totals = Some(t);
        }
        let single = p.paths.len() == 1;
        let e = fs_ops::entry(p.paths[0].clone());
        let title = if single { format!("{} Properties", e.name) } else { format!("{} items Properties", p.paths.len()) };
        let old_name = e.name.clone();
        let (mut open, mut ok, mut apply, mut cancel) = (true, false, false, false);
        egui::Window::new(title).id("props".into()).open(&mut open).collapsible(false).resizable(true).default_width(380.0)
            .default_pos(ctx.screen_rect().center() - vec2(190.0, 200.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut p.details, false, "General");
                    ui.selectable_value(&mut p.details, true, "Details");
                });
                ui.separator();
                egui::Grid::new("props-grid").num_columns(2).spacing(vec2(16.0, 8.0)).max_col_width(260.0).show(ui, |ui| {
                    if p.details {
                        field(ui, "Full path", e.path.display().to_string());
                        field(ui, "Extension", crate::extension_text(&e));
                        if let Ok((w, h)) = image::image_dimensions(&e.path) {
                            field(ui, "Dimensions", format!("{w} × {h}"));
                        }
                        return;
                    }
                    ui.label(egui::RichText::new(crate::theme::icon(&e.path, e.dir)).size(34.0));
                    if single && e.path.file_name().is_some() {
                        ui.text_edit_singleline(&mut p.name);
                    } else {
                        ui.label(if single { e.path.display().to_string() } else { "Multiple items".into() });
                    }
                    ui.end_row();
                    field(ui, "Type", if single { crate::type_text(&e) } else { "Multiple types".into() });
                    field(ui, "Location", e.path.parent().unwrap_or(&e.path).display().to_string());
                    match p.totals {
                        Some((bytes, files, folders)) => {
                            field(ui, "Size", format!("{} ({bytes} bytes)", size_text(bytes)));
                            if e.dir || !single {
                                field(ui, "Contains", format!("{files} files, {folders} folders"));
                            }
                        }
                        None => field(ui, "Size", "Calculating..."),
                    }
                    if single {
                        field(ui, "Created", modified_text(e.created));
                        field(ui, "Modified", modified_text(e.time));
                        field(ui, "Accessed", modified_text(e.accessed));
                        ui.label(egui::RichText::new("Attributes").weak());
                        ui.horizontal(|ui| {
                            ui.add_enabled(!e.dir, egui::Checkbox::new(&mut p.readonly, "Read-only"));
                            ui.add_enabled(cfg!(windows), egui::Checkbox::new(&mut p.hidden, "Hidden"));
                        });
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    apply = ui.button("Apply").clicked();
                    cancel = ui.button("Cancel").clicked();
                    ok = ui.button("OK").clicked();
                });
            });
        if ok || apply {
            let mut result = if single { p.apply() } else { Ok(()) };
            let renamed = single && p.name != old_name && e.path.file_name().is_some();
            if result.is_ok() && renamed {
                let to = e.path.with_file_name(&p.name);
                result = if p.name.is_empty() || p.name.contains(['/', '\\']) || p.name == ".." || to.exists() {
                    Err("That name is invalid or taken".into())
                } else {
                    fs::rename(&e.path, &to).map_err(|x| x.to_string()).map(|_| {
                        self.undo.push(crate::Undo::Moved(vec![(e.path.clone(), to.clone())]));
                        self.sel = vec![to.clone()];
                        p.paths[0] = to;
                    })
                };
            }
            match result {
                Err(err) => self.status = err,
                Ok(()) => self.load(),
            }
        }
        if open && !ok && !cancel {
            self.props = Some(p);
        }
    }
}
