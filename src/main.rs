#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cache;
mod chrome;
mod clipboard;
mod convert;
mod dnd;
mod explorer;
mod fs_ops;
mod theme;
mod views;
mod wheel;

use eframe::egui::{self, Key, Modifiers, Sense};
use egui_phosphor::regular as ic;
use fs_ops::Entry;
use std::time::{Duration, Instant, SystemTime};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc, Arc,
    },
};

#[derive(Clone)]
struct Location {
    dir: PathBuf,
    gallery: bool,
    this_pc: bool,
}
struct Tab {
    dir: PathBuf,
    gallery: bool,
    this_pc: bool,
    back: Vec<Location>,
    fwd: Vec<Location>,
}
enum Undo {
    None,
    Created(Vec<PathBuf>),
    Moved(Vec<(PathBuf, PathBuf)>),
}
enum Msg {
    Done(Undo, Vec<String>),
    Found(Vec<Entry>),
    GalleryDone(usize, usize),
    Replace(Vec<Entry>),
}
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Folder,
    File,
    Rename,
    Delete,
    Props,
}
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Name,
    Size,
    Date,
    Type,
    DateCreated,
    DateAccessed,
    Extension,
}
#[derive(Clone, Copy, PartialEq)]
enum ViewMode {
    Details,
    List,
    Tiles,
    Content,
    SmallIcons,
    MediumIcons,
    LargeIcons,
    ExtraLargeIcons,
}
#[derive(Clone, Copy, PartialEq)]
enum GroupBy {
    None,
    Name,
    DateModified,
    Type,
    Size,
}
#[derive(Clone, Copy, PartialEq)]
enum Column {
    Name,
    DateModified,
    Type,
    Size,
    DateCreated,
    DateAccessed,
    Extension,
}
enum Act {
    Go(PathBuf),
    Gallery,
    ThisPc,
    Back,
    Fwd,
    Up,
    Click(usize),
    Menu(usize),
    Open(usize),
    Copy(bool),
    Paste,
    Undo,
    Ask(Ask),
    Zip,
    Unzip,
    Drop(Vec<PathBuf>, PathBuf),
    Refresh,
    All,
    Convert(Vec<PathBuf>, &'static str),
}

struct App {
    editing: bool,
    places: Vec<PathBuf>,
    tabs: Vec<Tab>,
    tab: usize,
    items: Vec<Entry>,
    sel: Vec<PathBuf>,
    clip: (Vec<PathBuf>, bool),
    undo: Vec<Undo>,
    ask: Option<(Ask, String)>,
    path: String,
    query: String,
    status: String,
    hidden: bool,
    view: ViewMode,
    group_by: GroupBy,
    columns: Vec<Column>,
    show_extensions: bool,
    sort: Sort,
    desc: bool,
    job: Option<mpsc::Receiver<Msg>>,
    search: Option<mpsc::Receiver<Msg>>,
    done: Arc<AtomicUsize>,
    total: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
    seen: Option<SystemTime>,
    checked: Instant,
    thumbs: views::Thumbs,
    folder_icon: egui::TextureHandle,
    pill: usize,
    wheel: Option<wheel::Wheel>,
    ctx: egui::Context,
    /// Bumped whenever the items change.
    gen: u64,
    layout: std::rc::Rc<cache::Layout>,
    selected: Option<std::rc::Rc<cache::Selected>>,
    listing: Option<(mpsc::Receiver<std::io::Result<Vec<Entry>>>, Instant)>,
    listed: PathBuf,
    timing: String,
    dragged_out: Option<(Vec<PathBuf>, Instant)>,
    props: Option<explorer::Props>,
    widths: [f32; 7],
    navigation: bool,
    details: bool,
    /// Open theme wheel: the style to go back to if cancelled.
    themes: Option<usize>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into())
}

#[cfg(windows)]
fn known_folder(name: &str) -> Option<PathBuf> {
    use std::{ffi::c_void, os::windows::ffi::OsStringExt, ptr};

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            folder: *const Guid,
            flags: u32,
            token: isize,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(memory: *mut c_void);
    }

    let id = match name {
        "Desktop" => Guid {
            data1: 0xb4bfcc3a,
            data2: 0xdb2c,
            data3: 0x424c,
            data4: [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41],
        },
        "Documents" => Guid {
            data1: 0xfdd39ad0,
            data2: 0x238f,
            data3: 0x46af,
            data4: [0xad, 0xb4, 0x6c, 0x85, 0x48, 0x03, 0x69, 0xc7],
        },
        "Downloads" => Guid {
            data1: 0x374de290,
            data2: 0x123f,
            data3: 0x4565,
            data4: [0x91, 0x64, 0x39, 0xc4, 0x92, 0x5e, 0x46, 0x7b],
        },
        "Pictures" => Guid {
            data1: 0x33e28130,
            data2: 0x4e1e,
            data3: 0x4676,
            data4: [0x83, 0x5a, 0x98, 0x39, 0x5c, 0x3b, 0xc3, 0xbb],
        },
        "Music" => Guid {
            data1: 0x4bd8d571,
            data2: 0x6d19,
            data3: 0x48d3,
            data4: [0xbe, 0x97, 0x42, 0x22, 0x20, 0x08, 0x0e, 0x43],
        },
        "Videos" => Guid {
            data1: 0x18989b1d,
            data2: 0x99b5,
            data3: 0x455b,
            data4: [0x84, 0x1c, 0xab, 0x7c, 0x74, 0xe4, 0xdd, 0xfc],
        },
        _ => return None,
    };
    let mut raw = ptr::null_mut();
    if unsafe { SHGetKnownFolderPath(&id, 0, 0, &mut raw) } < 0 || raw.is_null() {
        return None;
    }
    let mut len = 0;
    unsafe {
        while *raw.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            raw, len,
        )));
        CoTaskMemFree(raw.cast());
        Some(path)
    }
}

#[cfg(not(windows))]
fn known_folder(_: &str) -> Option<PathBuf> {
    None
}

fn places() -> Vec<PathBuf> {
    let h = home();
    let mut v = vec![h.clone()];
    let mut cloud_roots: Vec<PathBuf> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|key| std::env::var_os(key).map(PathBuf::from))
        .collect();
    cloud_roots.push(h.join("OneDrive"));
    for name in [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Music",
        "Videos",
    ] {
        let local = h.join(name);
        let redirected = cloud_roots
            .iter()
            .map(|root| root.join(name))
            .find(|p| p.is_dir());
        let place = known_folder(name)
            .filter(|p| p.is_dir())
            .or(redirected)
            .or_else(|| local.is_dir().then_some(local));
        if let Some(path) = place {
            v.push(path);
        }
    }
    v
}

fn drives() -> Vec<PathBuf> {
    if cfg!(windows) {
        (b'A'..=b'Z')
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .filter(|p| p.is_dir())
            .collect()
    } else {
        let mut v = vec![PathBuf::from("/")];
        for root in ["/Volumes", "/media", "/mnt"] {
            v.extend(
                fs::read_dir(root)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir()),
            );
        }
        v
    }
}

fn gallery_roots() -> Vec<PathBuf> {
    let mut v = vec![home()];
    if cfg!(windows) {
        v.extend(drives().into_iter().filter(|d| !d.starts_with("C:\\")));
    }
    v
}

/// Skips app data, hidden and build folders, which only hold program icons.
fn include_gallery_entry(entry: &walkdir::DirEntry) -> bool {
    let n = entry.file_name().to_string_lossy();
    entry.depth() == 0
        || !(n.starts_with(['.', '$'])
            || [
                "AppData",
                "node_modules",
                "target",
                "Windows",
                "Program Files",
                "Program Files (x86)",
                "ProgramData",
            ]
            .contains(&n.as_ref()))
}

fn size_text(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1048575 => format!("{:.1} KB", n as f64 / 1024.0),
        1048576..=1073741823 => format!("{:.1} MB", n as f64 / 1048576.0),
        _ => format!("{:.2} GB", n as f64 / 1073741824.0),
    }
}

fn age(t: Option<SystemTime>) -> String {
    let Some(s) = t.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()) else {
        return String::new();
    };
    match s {
        0..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}

fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico"
        )
    })
}

fn modified_text(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return String::new();
    };
    let (year, month, day, hour, minute) = views::local(time);
    format!(
        "{month}/{day}/{year}  {}:{minute:02} {}",
        (hour + 11) % 12 + 1,
        if hour < 12 { "AM" } else { "PM" }
    )
}

fn extension_text(entry: &Entry) -> String {
    entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn type_text(entry: &Entry) -> String {
    if entry.dir {
        "File folder".into()
    } else if entry.path.extension().is_some() {
        format!("{} file", extension_text(entry).to_uppercase())
    } else {
        "File".into()
    }
}

fn display_name(entry: &Entry, show_extensions: bool) -> String {
    if !show_extensions && !entry.dir && entry.path.extension().is_some() {
        entry
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        entry.name.clone()
    }
}

fn group_name(entry: &Entry, group: GroupBy, today: (i64, u32, u32, u64, u64)) -> String {
    match group {
        GroupBy::None => String::new(),
        GroupBy::DateModified => date_group(entry.time, today).into(),
        GroupBy::Type => type_text(entry),
        GroupBy::Size => match entry.size {
            0 => "Empty".into(),
            1..=1023 => "Under 1 KB".into(),
            1024..=1_048_575 => "1 KB to 1 MB".into(),
            1_048_576..=104_857_599 => "1 MB to 100 MB".into(),
            _ => "100 MB and larger".into(),
        },
        GroupBy::Name => entry
            .name
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase().to_string())
            .filter(|c| c.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "#".into()),
    }
}

fn grouped_entries(
    items: &[Entry],
    shown: &[usize],
    group_by: GroupBy,
    today: (i64, u32, u32, u64, u64),
) -> Vec<(String, Vec<usize>)> {
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> =
        std::collections::BTreeMap::new();
    for &i in shown {
        groups
            .entry(group_name(&items[i], group_by, today))
            .or_default()
            .push(i);
    }
    let mut groups: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    if group_by == GroupBy::DateModified {
        const DATE_GROUPS: [&str; 7] = [
            "Today",
            "Yesterday",
            "Last week",
            "Earlier this month",
            "Earlier this year",
            "Older",
            "Future",
        ];
        groups.sort_by_key(|(name, _)| {
            DATE_GROUPS
                .iter()
                .position(|group| *group == name)
                .unwrap_or(99)
        });
    }
    groups
}

fn column_label(column: Column) -> &'static str {
    match column {
        Column::Name => "Name",
        Column::DateModified => "Date modified",
        Column::Type => "Type",
        Column::Size => "Size",
        Column::DateCreated => "Date created",
        Column::DateAccessed => "Date accessed",
        Column::Extension => "Extension",
    }
}

fn column_sort(column: Column) -> Sort {
    match column {
        Column::Name => Sort::Name,
        Column::DateModified => Sort::Date,
        Column::Type => Sort::Type,
        Column::Size => Sort::Size,
        Column::DateCreated => Sort::DateCreated,
        Column::DateAccessed => Sort::DateAccessed,
        Column::Extension => Sort::Extension,
    }
}

fn day_number(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let shifted_month = i64::from(month) + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    era * 146097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
}

fn date_group(time: Option<SystemTime>, today: (i64, u32, u32, u64, u64)) -> &'static str {
    let Some(time) = time else { return "Older" };
    let (year, month, day, ..) = views::local(time);
    date_group_for((year, month, day), today)
}

fn date_group_for(
    (year, month, day): (i64, u32, u32),
    today: (i64, u32, u32, u64, u64),
) -> &'static str {
    let delta = day_number(today.0, today.1, today.2) - day_number(year, month, day);
    match delta {
        0 => "Today",
        1 => "Yesterday",
        2..=13 => "Last week",
        n if n < 0 => "Future",
        _ if year == today.0 && month == today.1 => "Earlier this month",
        _ if year == today.0 => "Earlier this year",
        _ => "Older",
    }
}

impl App {
    fn dir(&self) -> PathBuf {
        self.tabs[self.tab].dir.clone()
    }

    fn load(&mut self) {
        let dir = self.dir();
        self.search = None;
        self.listing = None;
        self.gen += 1;
        let (gallery, this_pc) = (self.tabs[self.tab].gallery, self.tabs[self.tab].this_pc);
        self.path = if gallery {
            "Gallery".into()
        } else if this_pc {
            "This PC".into()
        } else {
            dir.display().to_string()
        };
        if gallery || this_pc || self.is_home() {
            self.listed.clear();
        }
        if gallery {
            self.items.clear();
            self.sel.clear();
            self.seen = None;
            self.status = "Scanning mounted drives for pictures...".into();
            let (tx, rx) = mpsc::channel();
            self.search = Some(rx);
            std::thread::spawn(move || {
                let (mut batch, mut found, mut errors) = (Vec::with_capacity(64), 0, 0);
                let mut visited = 0usize;
                let saved: Vec<Entry> = fs::read_to_string(cache::gallery_file())
                    .unwrap_or_default()
                    .lines()
                    .map(|line| fs_ops::entry(line.into()))
                    .filter(|e| e.size > 20_000)
                    .collect();
                let fresh = saved.is_empty();
                if !fresh && tx.send(Msg::Found(saved)).is_err() {
                    return;
                }
                let mut all: Vec<PathBuf> = vec![];
                for root in gallery_roots() {
                    for entry in walkdir::WalkDir::new(root)
                        .into_iter()
                        .filter_entry(include_gallery_entry)
                    {
                        visited += 1;
                        if visited % 2048 == 0 && tx.send(Msg::Found(Vec::new())).is_err() {
                            return;
                        }
                        match entry {
                            Ok(e)
                                if e.file_type().is_file()
                                    && is_image(e.path())
                                    && e.metadata().is_ok_and(|m| m.len() > 20_000) =>
                            {
                                all.push(e.path().to_path_buf());
                                batch.push(fs_ops::entry(e.into_path()));
                                found += 1;
                                if fresh && batch.len() == 64
                                    && tx.send(Msg::Found(std::mem::take(&mut batch))).is_err()
                                {
                                    return;
                                }
                            }
                            Ok(_) => {}
                            Err(_) => errors += 1,
                        }
                    }
                }
                let lines: Vec<_> = all.iter().filter_map(|p| p.to_str()).collect();
                let _ = fs::write(cache::gallery_file(), lines.join("\n"));
                let rest = if fresh { Msg::Found(batch) } else { Msg::Replace(all.into_iter().map(fs_ops::entry).collect()) };
                if tx.send(rest).is_err() {
                    return;
                }
                let _ = tx.send(Msg::GalleryDone(found, errors));
            });
            return;
        }
        if this_pc {
            self.items = drives()
                .into_iter()
                .map(|p| {
                    let mut e = fs_ops::entry(p.clone());
                    e.name = format!(
                        "Local Disk ({})",
                        p.display().to_string().trim_end_matches(['\\', '/'])
                    );
                    e
                })
                .collect();
            self.seen = None;
            self.sel.clear();
            self.arrange();
            return;
        }
        if self.is_home() {
            self.seen = fs::metadata(&dir).and_then(|m| m.modified()).ok();
            self.items = self
                .places
                .iter()
                .skip(1)
                .map(|p| fs_ops::entry(p.clone()))
                .collect();
            self.items.extend(views::recent());
            self.sel.retain(|p| p.exists());
            return;
        }
        self.seen = fs::metadata(&dir).and_then(|m| m.modified()).ok();
        if self.listed != dir {
            self.items.clear();
            self.listed = dir.clone();
        }
        let (tx, rx) = mpsc::channel();
        self.listing = Some((rx, Instant::now()));
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fs_ops::list(&dir));
            ctx.request_repaint();
        });
    }

    fn receive_listing(&mut self) {
        let Some((rx, started)) = &self.listing else { return };
        let Ok(result) = rx.try_recv() else { return };
        let ms = started.elapsed().as_millis();
        self.listing = None;
        match result {
            Ok(v) => {
                self.timing = format!("Opened in {ms} ms");
                self.items = v;
            }
            Err(e) => {
                self.items.clear();
                self.status = e.to_string();
            }
        }
        self.arrange();
        let dir = self.dir();
        self.sel.retain(|p| p.parent() == Some(dir.as_path()) && p.exists());
    }

    fn arrange(&mut self) {
        self.gen += 1;
        let (s, d) = (self.sort, self.desc);
        self.items.sort_by(|a, b| {
            b.dir.cmp(&a.dir).then_with(|| {
                let o = match s {
                    Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    Sort::Size => a.size.cmp(&b.size),
                    Sort::Date => a.time.cmp(&b.time),
                    Sort::Type => type_text(a).cmp(&type_text(b)),
                    Sort::DateCreated => a.created.cmp(&b.created),
                    Sort::DateAccessed => a.accessed.cmp(&b.accessed),
                    Sort::Extension => extension_text(a).cmp(&extension_text(b)),
                };
                if d {
                    o.reverse()
                } else {
                    o
                }
            })
        });
    }

    fn go(&mut self, p: PathBuf) {
        if !p.is_dir() {
            self.status = "Folder not found".into();
            return;
        }
        let t = &mut self.tabs[self.tab];
        t.back.push(Location {
            dir: t.dir.clone(),
            gallery: t.gallery,
            this_pc: t.this_pc,
        });
        t.dir = p;
        t.gallery = false;
        t.this_pc = false;
        t.fwd.clear();
        self.sel.clear();
        self.query.clear();
        self.load();
    }

    fn go_virtual(&mut self, gallery: bool) {
        let t = &mut self.tabs[self.tab];
        t.back.push(Location {
            dir: t.dir.clone(),
            gallery: t.gallery,
            this_pc: t.this_pc,
        });
        t.gallery = gallery;
        t.this_pc = !gallery;
        t.fwd.clear();
        self.sel.clear();
        self.query.clear();
        self.load();
    }

    fn spawn(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce(&AtomicUsize, &AtomicBool) -> (Undo, Vec<String>) + Send + 'static,
    ) {
        if self.job.is_some() {
            self.status = "Wait for the current task".into();
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (ctx, done, cancel) = (ctx.clone(), self.done.clone(), self.cancel.clone());
        done.store(0, Relaxed);
        self.total.store(0, Relaxed);
        cancel.store(false, Relaxed);
        self.job = Some(rx);
        std::thread::spawn(move || {
            let (u, e) = f(&done, &cancel);
            let _ = tx.send(Msg::Done(u, e));
            ctx.request_repaint();
        });
    }

    fn transfer(&mut self, ctx: &egui::Context, src: Vec<PathBuf>, dir: PathBuf, cut: bool) {
        let total = self.total.clone();
        self.spawn(ctx, move |done, cancel| {
            total.store(src.iter().map(|p| fs_ops::count(p)).sum(), Relaxed);
            let (mut made, mut errs) = (vec![], vec![]);
            for s in src {
                if cut && s.parent() == Some(dir.as_path()) {
                    continue;
                }
                match fs_ops::transfer(&s, &dir, cut, done, cancel) {
                    Ok(d) => made.push((s, d)),
                    Err(e) => errs.push(format!("{}: {e}", s.display())),
                }
            }
            (
                if cut {
                    Undo::Moved(made)
                } else {
                    Undo::Created(made.into_iter().map(|m| m.1).collect())
                },
                errs,
            )
        });
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        if self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc {
            return;
        }
        if self.query.is_empty() {
            self.load();
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (root, q, ctx, hidden) = (
            self.dir(),
            self.query.to_lowercase(),
            ctx.clone(),
            self.hidden,
        );
        self.items.clear();
        self.sel.clear();
        self.listing = None;
        self.listed.clear();
        self.gen += 1;
        self.search = Some(rx);
        std::thread::spawn(move || {
            let walk = walkdir::WalkDir::new(root)
                .min_depth(1)
                .into_iter()
                .filter_entry(|e| hidden || !e.file_name().to_string_lossy().starts_with('.'));
            for e in walk.flatten() {
                if e.file_name().to_string_lossy().to_lowercase().contains(&q) {
                    if tx
                        .send(Msg::Found(vec![fs_ops::entry(e.into_path())]))
                        .is_err()
                    {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
    }

    fn act(&mut self, ctx: &egui::Context, a: Act) {
        match a {
            Act::Go(p) => self.go(p),
            Act::Gallery => {
                self.go_virtual(true);
            }
            Act::ThisPc => self.go_virtual(false),
            Act::Up => {
                if let Some(p) = self.dir().parent() {
                    self.go(p.to_path_buf())
                }
            }
            Act::Back | Act::Fwd => {
                let back = matches!(a, Act::Back);
                let t = &mut self.tabs[self.tab];
                let next = if back { t.back.pop() } else { t.fwd.pop() };
                if let Some(p) = next {
                    let old = Location {
                        dir: t.dir.clone(),
                        gallery: t.gallery,
                        this_pc: t.this_pc,
                    };
                    t.dir = p.dir;
                    t.gallery = p.gallery;
                    t.this_pc = p.this_pc;
                    if back {
                        t.fwd.push(old)
                    } else {
                        t.back.push(old)
                    }
                    self.load();
                }
            }
            Act::Click(i) => {
                let p = self.items[i].path.clone();
                let (multi, range) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
                let anchor = self
                    .sel
                    .first()
                    .and_then(|a| self.items.iter().position(|e| &e.path == a));
                match anchor {
                    Some(a) if range => {
                        let first = self.sel[0].clone();
                        self.sel = vec![first];
                        for e in &self.items[a.min(i)..=a.max(i)] {
                            if !self.sel.contains(&e.path)
                                && (self.hidden || !e.hidden)
                            {
                                self.sel.push(e.path.clone());
                            }
                        }
                    }
                    _ if multi => match self.sel.iter().position(|x| *x == p) {
                        Some(n) => {
                            self.sel.remove(n);
                        }
                        None => self.sel.push(p),
                    },
                    _ => self.sel = vec![p],
                }
            }
            Act::Menu(i) => {
                let p = self.items[i].path.clone();
                if !self.sel.contains(&p) {
                    self.sel = vec![p];
                }
                if let Some(at) = ctx.input(|i| i.pointer.interact_pos()) {
                    self.wheel = Some(wheel::Wheel::new(ctx, at, self.sel.clone()));
                }
            }
            Act::Open(i) => {
                let e = &self.items[i];
                if e.dir {
                    let p = e.path.clone();
                    self.go(p);
                } else if let Err(err) = open::that_detached(&e.path) {
                    self.status = err.to_string();
                }
            }
            Act::All => {
                self.sel = self
                    .items
                    .iter()
                    .filter(|e| self.hidden || !e.hidden)
                    .map(|e| e.path.clone())
                    .collect()
            }
            Act::Copy(cut) => {
                if !self.sel.is_empty() {
                    self.clip = (self.sel.clone(), cut);
                    if let Err(e) = clipboard::set_files(&self.sel) {
                        self.status = format!("Could not copy files to the system clipboard: {e}");
                    }
                }
            }
            Act::Paste if self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc => {
                self.status = "Open a folder before pasting".into();
            }
            Act::Paste => {
                let external = match clipboard::get_files() {
                    Ok(paths) => paths,
                    Err(e) => {
                        self.status =
                            format!("Could not read files from the system clipboard: {e}");
                        return;
                    }
                };
                let (mut src, mut cut) = self.clip.clone();
                if src.is_empty() || external != src {
                    src = external;
                    cut = false;
                }
                if cut {
                    self.clip.0.clear();
                }
                if !src.is_empty() {
                    self.transfer(ctx, src, self.dir(), cut);
                }
            }
            Act::Drop(src, dir) => {
                if !src.contains(&dir) {
                    let cut = dnd::moves(ctx, &src, &dir);
                    self.transfer(ctx, src, dir, cut)
                }
            }
            Act::Undo => match self.undo.pop() {
                Some(Undo::Created(v)) => {
                    if let Err(e) = trash::delete_all(v) {
                        self.status = e.to_string();
                    }
                    self.load();
                }
                Some(Undo::Moved(v)) => self.spawn(ctx, move |done, cancel| {
                    let mut errs = vec![];
                    for (from, to) in v {
                        if from.exists() {
                            errs.push(format!("{} already exists", from.display()));
                            continue;
                        }
                        if fs::rename(&to, &from).is_ok() {
                            continue;
                        }
                        let Some(parent) = from.parent() else {
                            continue;
                        };
                        match fs_ops::transfer(&to, parent, true, done, cancel) {
                            Ok(p) => {
                                if let Err(e) = fs::rename(p, &from) {
                                    errs.push(e.to_string())
                                }
                            }
                            Err(e) => errs.push(e.to_string()),
                        }
                    }
                    (Undo::None, errs)
                }),
                _ => self.status = "Nothing to undo".into(),
            },
            Act::Ask(k) => {
                if (self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc)
                    && matches!(k, Ask::Folder | Ask::File)
                {
                    self.status = "Open a folder before creating files".into();
                    return;
                }
                if matches!(k, Ask::Rename | Ask::Delete | Ask::Props) && self.sel.is_empty() {
                    return;
                }
                if k == Ask::Props {
                    self.props = Some(explorer::Props::new(self.sel.clone()));
                    return;
                }
                let text = match k {
                    Ask::Rename => self.sel[0]
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    _ => String::new(),
                };
                self.ask = Some((k, text));
            }
            Act::Zip if self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc => {
                self.status = "Open a folder before creating an archive".into();
            }
            Act::Zip => {
                if !self.sel.is_empty() {
                    let (src, out) = (
                        self.sel.clone(),
                        fs_ops::unique(self.dir().join("Archive.zip")),
                    );
                    self.spawn(ctx, move |_, _| match fs_ops::compress(&src, &out) {
                        Ok(()) => (Undo::Created(vec![out]), vec![]),
                        Err(e) => (Undo::None, vec![e.to_string()]),
                    });
                }
            }
            Act::Unzip if self.tabs[self.tab].gallery || self.tabs[self.tab].this_pc => {
                self.status = "Open a folder before extracting an archive".into();
            }
            Act::Unzip => {
                if let Some(f) = self.sel.first().cloned() {
                    self.spawn(ctx, move |_, _| match fs_ops::extract(&f) {
                        Ok(p) => (Undo::Created(vec![p]), vec![]),
                        Err(e) => (Undo::None, vec![e.to_string()]),
                    });
                }
            }
            Act::Convert(files, to) => {
                self.status = format!("Converting to {}...", to.to_uppercase());
                self.spawn(ctx, move |_, _| {
                    let (mut made, mut errs) = (vec![], vec![]);
                    for f in files {
                        match convert::run(&f, to) {
                            Ok(p) => made.push(p),
                            Err(e) => errs.push(e),
                        }
                    }
                    (Undo::Created(made), errs)
                });
            }
            Act::Refresh => {
                self.places = places();
                self.load()
            }
        }
    }

    fn confirm(&mut self, ctx: &egui::Context, kind: Ask, text: String) {
        if kind == Ask::Delete {
            let doomed = self.sel.clone();
            self.status = format!("Deleting {} item(s)...", doomed.len());
            self.spawn(ctx, move |_, _| {
                (Undo::None, trash::delete_all(doomed).err().map(|e| e.to_string()).into_iter().collect())
            });
            return;
        }
        let dir = self.dir();
        let result: Result<Undo, String> = match kind {
            Ask::Delete => return,
            Ask::Props => return,
            _ if text.is_empty() || text.contains(['/', '\\']) || text == "." || text == ".." => {
                Err("Invalid name".into())
            }
            Ask::Folder => {
                let p = dir.join(&text);
                fs::create_dir(&p)
                    .map(|_| Undo::Created(vec![p]))
                    .map_err(|e| e.to_string())
            }
            Ask::File => {
                let p = dir.join(&text);
                fs::File::create_new(&p)
                    .map(|_| Undo::Created(vec![p]))
                    .map_err(|e| e.to_string())
            }
            Ask::Rename => {
                let from = self.sel[0].clone();
                let to = from.with_file_name(&text);
                if to.exists() {
                    Err("That name is taken".into())
                } else {
                    fs::rename(&from, &to)
                        .map(|_| Undo::Moved(vec![(from, to)]))
                        .map_err(|e| e.to_string())
                }
            }
        };
        match result {
            Ok(u) => self.undo.push(u),
            Err(e) => self.status = e,
        }
        self.load();
    }

    fn item(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        acts: &mut Vec<Act>,
        thumbs_wanted: &mut Vec<PathBuf>,
        item_rects: &mut Vec<(PathBuf, egui::Rect)>,
    ) {
        let e = &self.items[i];
        let selected = self.sel.contains(&e.path);
        let name = if self.search.is_some() && !self.tabs[self.tab].gallery {
            e.path.display().to_string()
        } else {
            display_name(e, self.show_extensions)
        };
        let full_rect = match self.view {
            ViewMode::List => {
                let result = ui.allocate_ui(egui::vec2(ui.available_width(), 32.0), |ui| {
                    ui.horizontal(|ui| {
                        self.draw_item_icon(ui, e, 24.0, thumbs_wanted);
                        let response = ui.selectable_label(selected, &name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !e.dir {
                                ui.label(size_text(e.size));
                            }
                            ui.label(age(e.time));
                        });
                        response
                    })
                    .inner
                });
                result.response.rect
            }
            ViewMode::Tiles => {
                let result = ui.allocate_ui(egui::vec2(280.0, 92.0), |ui| {
                    ui.horizontal(|ui| {
                        self.draw_item_icon(ui, e, 64.0, thumbs_wanted);
                        ui.vertical(|ui| {
                            let response = ui.selectable_label(selected, &name);
                            ui.label(type_text(e));
                            ui.label(if e.dir {
                                String::new()
                            } else {
                                size_text(e.size)
                            });
                            response
                        })
                        .inner
                    })
                    .inner
                });
                result.response.rect
            }
            ViewMode::Content => {
                let result = ui.allocate_ui(egui::vec2(460.0, 88.0), |ui| {
                    ui.horizontal(|ui| {
                        self.draw_item_icon(ui, e, 64.0, thumbs_wanted);
                        ui.vertical(|ui| {
                            let response = ui.selectable_label(selected, &name);
                            ui.label(format!("Date modified: {}", modified_text(e.time)));
                            ui.label(if e.dir {
                                "File folder".to_string()
                            } else {
                                format!("{}  {}", type_text(e), size_text(e.size))
                            });
                            response
                        })
                        .inner
                    })
                    .inner
                });
                result.response.rect
            }
            ViewMode::SmallIcons
            | ViewMode::MediumIcons
            | ViewMode::LargeIcons
            | ViewMode::ExtraLargeIcons => {
                let (width, height, icon_size) = match self.view {
                    ViewMode::SmallIcons => (176.0, 46.0, 30.0),
                    ViewMode::MediumIcons => (144.0, 122.0, 76.0),
                    ViewMode::LargeIcons => (190.0, 184.0, 132.0),
                    ViewMode::ExtraLargeIcons => (256.0, 252.0, 192.0),
                    _ => unreachable!(),
                };
                let result = ui.allocate_ui(egui::vec2(width, height), |ui| {
                    if self.view == ViewMode::SmallIcons {
                        ui.horizontal(|ui| {
                            self.draw_item_icon(ui, e, icon_size, thumbs_wanted);
                            ui.selectable_label(selected, &name)
                        })
                        .inner
                    } else {
                        ui.vertical_centered(|ui| {
                            self.draw_item_icon(ui, e, icon_size, thumbs_wanted);
                            let max_chars = (width / 8.0) as usize;
                            let short: String = name.chars().take(max_chars).collect();
                            ui.add_sized(
                                [width - 8.0, 32.0],
                                egui::Label::new(short).truncate().sense(Sense::click()),
                            )
                        })
                        .inner
                    }
                });
                result.response.rect
            }
            ViewMode::Details => unreachable!(),
        };
        let r = ui.interact(full_rect, ui.id().with(&e.path), Sense::click_and_drag());
        self.respond(r.clone(), i, acts);
        item_rects.push((e.path.clone(), r.rect));
    }

    fn draw_item_icon(
        &self,
        ui: &mut egui::Ui,
        e: &Entry,
        size: f32,
        _: &mut Vec<PathBuf>,
    ) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
        if e.dir {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(self.folder_icon.id(), rect, uv, egui::Color32::WHITE);
        } else if !self.thumbs.paint(ui.painter(), rect, &e.path) {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, theme::icon(&e.path, false),
                egui::FontId::proportional(size * 0.65), egui::Color32::from_rgb(165, 165, 175));
        }
    }

    fn respond(&self, r: egui::Response, i: usize, acts: &mut Vec<Act>) {
        let e = &self.items[i];
        let selected = self.sel.contains(&e.path);
        let r = r.on_hover_text(&e.name);
        if r.drag_started() {
            r.dnd_set_drag_payload(if selected {
                self.sel.clone()
            } else {
                vec![e.path.clone()]
            });
        }
        if e.dir {
            dnd::target(&r, &e.path, acts);
        }
        if r.double_clicked() {
            acts.push(Act::Open(i));
        } else if r.clicked() {
            acts.push(Act::Click(i));
        }
        if r.secondary_clicked() {
            acts.push(Act::Menu(i));
        }
    }

    fn update_mouse_selection(
        &mut self,
        ctx: &egui::Context,
        area: egui::Response,
        rects: &[(PathBuf, egui::Rect)],
        acts: &mut Vec<Act>,
    ) {
        if area.dragged() {
            let (start, current, additive) = ctx.input(|i| {
                (
                    i.pointer.press_origin(),
                    i.pointer.interact_pos(),
                    i.modifiers.command,
                )
            });
            if let (Some(start), Some(current)) = (start, current) {
                let selection = egui::Rect::from_two_pos(start, current).intersect(area.rect);
                let mut paths = if additive {
                    self.sel.clone()
                } else {
                    Vec::new()
                };
                for (path, rect) in rects {
                    if selection.intersects(*rect) && !paths.contains(path) {
                        paths.push(path.clone());
                    }
                }
                self.sel = paths;
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("selection-box"),
                ))
                .rect_stroke(
                    selection,
                    0.0,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 145, 245)),
                );
            }
        } else if area.clicked() {
            self.sel.clear();
        }
        area.clone().context_menu(|ui| self.blank_menu(ui, acts));
        // Dropped on empty space or a file (folders have already claimed theirs): into this folder.
        let tab = &self.tabs[self.tab];
        let over = ctx.input(|i| i.pointer.any_released() && i.pointer.interact_pos().is_some_and(|at| area.rect.contains(at)));
        if over && !tab.gallery && !tab.this_pc {
            if let Some(files) = egui::DragAndDrop::take_payload::<Vec<PathBuf>>(ctx) {
                if files.iter().any(|f| f.parent() != Some(tab.dir.as_path())) {
                    acts.push(Act::Drop((*files).clone(), tab.dir.clone()));
                }
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let mut acts = vec![];
        theme::backdrop(ctx);
        // Background results
        if let Some(Ok(Msg::Done(u, errs))) = self.job.as_ref().map(|r| r.try_recv()) {
            self.job = None;
            self.undo.push(u);
            self.status = errs.join("; ");
            self.load();
        }
        self.receive_listing();
        let mut arrived = false;
        if let Some(rx) = &self.search {
            for m in rx.try_iter().take(500) {
                arrived = true;
                match m {
                    Msg::Replace(v) => self.items = v,
                    Msg::Found(v) => self.items.extend(v),
                    Msg::GalleryDone(found, errors) => {
                        self.status = if errors == 0 {
                            format!("Gallery scan complete: {found} pictures")
                        } else {
                            format!("Gallery scan complete: {found} pictures; {errors} locations could not be read")
                        };
                    }
                    _ => {}
                }
            }
        }
        if arrived {
            self.gen += 1;
            if self.tabs[self.tab].gallery {
                self.items.sort_by(|a, b| b.time.cmp(&a.time));
            }
        }
        // Auto refresh when the folder changes
        if self.checked.elapsed() > Duration::from_secs(1) {
            self.checked = Instant::now();
            let tab = &self.tabs[self.tab];
            if !tab.gallery
                && !tab.this_pc
                && self.search.is_none()
                && fs::metadata(self.dir()).and_then(|m| m.modified()).ok() != self.seen
            {
                self.load();
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));

        if self.ask.is_none() && self.wheel.is_none() && self.themes.is_none() && !ctx.wants_keyboard_input() {
            ctx.input_mut(|i| {
                for e in &i.events {
                    match e {
                        egui::Event::Copy => acts.push(Act::Copy(false)),
                        egui::Event::Cut => acts.push(Act::Copy(true)),
                        egui::Event::Paste(_) => acts.push(Act::Paste),
                        _ => {}
                    }
                }
                for (m, k, a) in [
                    (Modifiers::COMMAND | Modifiers::SHIFT, Key::N, Act::Ask(Ask::Folder)),
                    (Modifiers::ALT, Key::Enter, Act::Ask(Ask::Props)),
                    (Modifiers::NONE, Key::Backspace, Act::Back),
                    (Modifiers::COMMAND, Key::A, Act::All),
                    (Modifiers::COMMAND, Key::Z, Act::Undo),
                    (Modifiers::ALT, Key::ArrowLeft, Act::Back),
                    (Modifiers::ALT, Key::ArrowRight, Act::Fwd),
                    (Modifiers::ALT, Key::ArrowUp, Act::Up),
                    (Modifiers::NONE, Key::F2, Act::Ask(Ask::Rename)),
                    (Modifiers::NONE, Key::F5, Act::Refresh),
                    (Modifiers::NONE, Key::Delete, Act::Ask(Ask::Delete)),
                ] {
                    if i.consume_key(m, k) {
                        acts.push(a);
                    }
                }
            });
        }

        self.top_bars(ctx, &mut acts);
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(16.0, 6.0)))
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(24.0);
                ui.label(format!(
                    "{} items, {} selected",
                    self.items.len(),
                    self.sel.len()
                ));
                if self.job.is_some() {
                    let (d, t) = (self.done.load(Relaxed), self.total.load(Relaxed));
                    ui.spinner();
                    if t > 0 {
                        ui.label(format!("{d}/{t}"));
                        if ui.button("Cancel").clicked() {
                            self.cancel.store(true, Relaxed);
                        }
                    }
                }
                ui.label(&self.status);
                ui.weak(&self.timing);
                self.view_switch(ui);
            })
        });
        egui::SidePanel::left("side")
            .default_width(190.0)
            .width_range(150.0..=320.0)
            .frame(egui::Frame::none().inner_margin(egui::Margin::same(10.0)))
            .show_animated(ctx, self.navigation, |ui| self.side_bar(ui, &mut acts));
        let info = self.selected();
        egui::SidePanel::right("details")
            .default_width(300.0)
            .min_width(260.0)
            .max_width(420.0)
            .resizable(true)
            .frame(egui::Frame::none().inner_margin(egui::Margin::same(20.0)))
            .show_animated(ctx, self.details, |ui| match self.sel.as_slice() {
                [p] => {
                    let Some(info) = &info else { return };
                    let e = &info.first;
                    ui.vertical_centered(|ui| {
                        if e.dir {
                            ui.add(
                                egui::Image::new((self.folder_icon.id(), egui::vec2(96.0, 96.0)))
                                    .fit_to_exact_size(egui::vec2(96.0, 96.0)),
                            );
                        } else if (is_image(p) || theme::is_video(p))
                            && self.thumbs.map.get(p).is_some_and(Option::is_some)
                        {
                            if let Some(Some(t)) = self.thumbs.map.get(p) {
                                ui.add(
                                    egui::Image::new((t.big.id(), egui::vec2(230.0, 132.0)))
                                        .fit_to_exact_size(egui::vec2(
                                            ui.available_width().min(230.0),
                                            132.0,
                                        )),
                                );
                            }
                        } else if is_image(p) {
                            ui.add(
                                egui::Image::new(format!("file://{}", p.display()))
                                    .max_width(ui.available_width()),
                            );
                        } else {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), Sense::hover());
                            if !self.thumbs.paint(ui.painter(), r, p) {
                                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, theme::icon(p, false),
                                    egui::FontId::proportional(56.0), ui.visuals().text_color());
                            }
                        }
                        ui.add_space(8.0);
                        ui.heading(p.file_name().unwrap_or_default().to_string_lossy());
                    });
                    ui.separator();
                    ui.strong("Details");
                    let kind = if e.dir {
                        "File folder".to_string()
                    } else {
                        format!(
                            "{} file",
                            p.extension()
                                .and_then(|x| x.to_str())
                                .unwrap_or("Unknown")
                                .to_uppercase()
                        )
                    };
                    ui.label(format!("Type: {kind}"));
                    ui.label(format!(
                        "File location: {}",
                        p.parent().unwrap_or(p).display()
                    ));
                    if !e.dir {
                        ui.label(format!("Size: {}", size_text(e.size)));
                    }
                    ui.label(format!("Date modified: {}", modified_text(e.time)));
                    ui.label(format!("Read-only: {}", info.readonly));
                    if ui.button(format!("{}  Properties", ic::WRENCH)).clicked() {
                        acts.push(Act::Ask(Ask::Props));
                    }
                }
                paths if !paths.is_empty() => {
                    let total_size = info.as_ref().map_or(0, |i| i.bytes);
                    ui.heading(format!("{} items selected", paths.len()));
                    ui.separator();
                    ui.strong("Details");
                    ui.label(format!("Size: {}", size_text(total_size)));
                    if ui.button(format!("{}  Properties", ic::WRENCH)).clicked() {
                        acts.push(Act::Ask(Ask::Props));
                    }
                }
                _ => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        let t = &self.tabs[self.tab];
                        let (icon, title) = if t.gallery {
                            (ic::IMAGES, "Gallery".to_string())
                        } else if t.this_pc {
                            (ic::DESKTOP, "This PC".to_string())
                        } else if self.is_home() {
                            (ic::HOUSE, "Home".to_string())
                        } else {
                            (
                                ic::FOLDER_OPEN,
                                t.dir
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            )
                        };
                        ui.label(egui::RichText::new(icon).size(96.0));
                        ui.add_space(30.0);
                        ui.heading(format!("{title} ({} items)", self.items.len()));
                        ui.add_space(12.0);
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(egui::Color32::from_white_alpha(14))
                            .rounding(8.0)
                            .inner_margin(16.0)
                            .show(ui, |ui| {
                                ui.label(format!("{}  Select a single file to get more information.", ic::INFO));
                            });
                    });
                }
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 16.0, right: 12.0, top: 6.0, bottom: 0.0 }))
            .show(ctx, |ui| {
            if self.is_home() {
                self.home_view(ui, &mut acts);
                return;
            }
            if self.tabs[self.tab].this_pc {
                self.this_pc_view(ui, &mut acts);
                return;
            }
            let query = self.query.to_lowercase();
            if self.tabs[self.tab].gallery {
                self.gallery_view(ui, &mut acts);
                return;
            }
            let mut thumbs_wanted = Vec::new();
            let mut item_rects = Vec::new();
            if self.view == ViewMode::Details {
                let w = ui.available_width();
                let visible_columns: Vec<Column> = self.columns.clone();
                let weights: Vec<f32> = visible_columns.iter().map(|c| self.widths[*c as usize]).collect();
                let weight_sum: f32 = weights.iter().sum();
                let widths: Vec<f32> = weights.iter().map(|v| w * v / weight_sum).collect();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (n, (column, width)) in visible_columns.iter().zip(&widths).enumerate() {
                        let sort = column_sort(*column);
                        let (head, response) = ui.allocate_exact_size(egui::vec2(*width, 34.0), Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(head, 4.0, egui::Color32::from_white_alpha(14));
                        }
                        let (at, anchor) = if *column == Column::Size {
                            (head.right_center() - egui::vec2(16.0, 0.0), egui::Align2::RIGHT_CENTER)
                        } else {
                            (head.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER)
                        };
                        ui.painter().text(at, anchor, column_label(*column), egui::FontId::proportional(12.5), egui::Color32::from_rgb(215, 215, 224));
                        if self.sort == sort {
                            let caret = if self.desc { ic::CARET_DOWN } else { ic::CARET_UP };
                            ui.painter().text(head.center_top() + egui::vec2(0.0, 4.0), egui::Align2::CENTER_CENTER, caret, egui::FontId::proportional(10.0), egui::Color32::WHITE);
                        }
                        if response.clicked() {
                            if self.sort == sort {
                                self.desc = !self.desc;
                            } else {
                                self.sort = sort;
                                self.desc = matches!(
                                    sort,
                                    Sort::Date
                                        | Sort::DateCreated
                                        | Sort::DateAccessed
                                        | Sort::Size
                                );
                            }
                            self.arrange();
                        }
                        if n + 1 < visible_columns.len() {
                            let x = ui.min_rect().right();
                            let grab = egui::Rect::from_x_y_ranges(x - 4.0..=x + 4.0, ui.min_rect().y_range());
                            let drag = ui
                                .interact(grab, ui.id().with(("column", n)), Sense::drag())
                                .on_hover_and_drag_cursor(egui::CursorIcon::ResizeColumn);
                            ui.painter().vline(x, grab.y_range(), egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(30)));
                            let (a, b) = (*column as usize, visible_columns[n + 1] as usize);
                            let min = 60.0 * weight_sum / w;
                            let d = (drag.drag_delta().x * weight_sum / w)
                                .max((min - self.widths[a]).min(0.0))
                                .min((self.widths[b] - min).max(0.0));
                            self.widths[a] += d;
                            self.widths[b] -= d;
                        }
                    }
                });

                let mut rows: Vec<(Option<String>, Option<usize>)> = Vec::new();
                for (name, members) in self.layout(&query).groups.iter().cloned() {
                    if self.group_by != GroupBy::None {
                        rows.push((Some(name), None));
                    }
                    rows.extend(members.into_iter().map(|i| (None, Some(i))));
                }
                let selection_area = ui.interact(
                    ui.available_rect_before_wrap(),
                    ui.id().with("selection-area"),
                    Sense::click_and_drag(),
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, 32.0, rows.len(), |ui, range| {
                        for row_index in range {
                            let (group, entry_index) = (&rows[row_index].0, rows[row_index].1);
                            let (row, response) = ui
                                .allocate_exact_size(egui::vec2(w, 32.0), Sense::click_and_drag());
                            if let Some(group) = group {
                                ui.painter().text(
                                    row.min + egui::vec2(10.0, 18.0),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{}  {group}", ic::CARET_DOWN),
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::from_rgb(120, 170, 245),
                                );
                                continue;
                            }
                            let i = entry_index.unwrap();
                            let entry = &self.items[i];
                            if self.sel.contains(&entry.path) || response.hovered() {
                                ui.painter().rect_filled(
                                    row,
                                    4.0,
                                    if self.sel.contains(&entry.path) {
                                        egui::Color32::from_rgba_unmultiplied(45, 110, 200, 170)
                                    } else {
                                        egui::Color32::from_white_alpha(16)
                                    },
                                );
                            }
                            self.respond(response.clone(), i, &mut acts);
                            item_rects.push((entry.path.clone(), row));
                            for (index, column) in visible_columns.iter().enumerate() {
                                let cell = egui::Rect::from_min_size(
                                    egui::pos2(
                                        row.left() + widths[..index].iter().sum::<f32>(),
                                        row.top(),
                                    ),
                                    egui::vec2(widths[index], 32.0),
                                );
                                if *column == Column::Name {
                                    let icon_area = egui::Rect::from_min_size(
                                        cell.min + egui::vec2(10.0, 5.0),
                                        egui::vec2(24.0, 22.0),
                                    );
                                    if entry.dir {
                                        ui.painter().image(
                                            self.folder_icon.id(),
                                            icon_area,
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            egui::Color32::WHITE,
                                        );
                                    } else if !self.thumbs.paint(ui.painter(), icon_area, &entry.path) {
                                        ui.painter().text(icon_area.center(), egui::Align2::CENTER_CENTER, theme::icon(&entry.path, false),
                                            egui::FontId::proportional(18.0), egui::Color32::from_rgb(190, 190, 200));
                                    }
                                }
                                let value = match column {
                                    Column::Name => display_name(entry, self.show_extensions),
                                    Column::DateModified => modified_text(entry.time),
                                    Column::Type => type_text(entry),
                                    Column::Size => {
                                        if entry.dir {
                                            String::new()
                                        } else {
                                            size_text(entry.size)
                                        }
                                    }
                                    Column::DateCreated => modified_text(entry.created),
                                    Column::DateAccessed => modified_text(entry.accessed),
                                    Column::Extension => extension_text(entry),
                                };
                                let left_pad = if *column == Column::Name { 46.0 } else { 10.0 };
                                ui.painter()
                                    .with_clip_rect(cell.intersect(ui.clip_rect()))
                                    .text(
                                        if *column == Column::Size { cell.right_center() - egui::vec2(16.0, 0.0) } else { cell.left_center() + egui::vec2(left_pad, 0.0) },
                                        if *column == Column::Name || *column != Column::Size { egui::Align2::LEFT_CENTER } else { egui::Align2::RIGHT_CENTER },
                                        value,
                                        egui::FontId::proportional(12.0),
                                        egui::Color32::from_rgb(205, 205, 213),
                                    );
                            }
                        }
                    });
                self.update_mouse_selection(ctx, selection_area, &item_rects, &mut acts);
            } else if self.view == ViewMode::List || self.view == ViewMode::Content {
                let row_height = if self.view == ViewMode::Content {
                    88.0
                } else {
                    32.0
                };
                let mut rows: Vec<(Option<String>, Option<usize>)> = Vec::new();
                for (name, members) in self.layout(&query).groups.iter().cloned() {
                    if self.group_by != GroupBy::None {
                        rows.push((Some(name), None));
                    }
                    rows.extend(members.into_iter().map(|i| (None, Some(i))));
                }
                let selection_area = ui.interact(
                    ui.available_rect_before_wrap(),
                    ui.id().with("selection-area"),
                    Sense::click_and_drag(),
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, rows.len(), |ui, visible| {
                        for row in visible {
                            if let Some(label) = &rows[row].0 {
                                ui.label(
                                    egui::RichText::new(label)
                                        .color(egui::Color32::from_rgb(120, 170, 245))
                                        .strong(),
                                );
                                continue;
                            }
                            let i = rows[row].1.unwrap();
                            self.item(ui, i, &mut acts, &mut thumbs_wanted, &mut item_rects);
                        }
                    });
                self.update_mouse_selection(ctx, selection_area, &item_rects, &mut acts);
            } else {
                let (cell_width, cell_height) = match self.view {
                    ViewMode::Tiles => (280.0, 92.0),
                    ViewMode::SmallIcons => (176.0, 46.0),
                    ViewMode::MediumIcons => (144.0, 122.0),
                    ViewMode::LargeIcons => (190.0, 184.0),
                    ViewMode::ExtraLargeIcons => (256.0, 252.0),
                    ViewMode::Content => unreachable!(),
                    _ => unreachable!(),
                };
                let cols = ((ui.available_width() / cell_width) as usize).max(1);
                let mut rows: Vec<(Option<String>, Vec<usize>)> = Vec::new();
                for (name, members) in self.layout(&query).groups.iter().cloned() {
                    if self.group_by != GroupBy::None {
                        rows.push((Some(name), Vec::new()));
                    }
                    rows.extend(members.chunks(cols).map(|items| (None, items.to_vec())));
                }
                let selection_area = ui.interact(
                    ui.available_rect_before_wrap(),
                    ui.id().with("selection-area"),
                    Sense::click_and_drag(),
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, cell_height, rows.len(), |ui, visible| {
                        for row_index in visible {
                            let (group, entries) = &rows[row_index];
                            if let Some(group) = group {
                                ui.allocate_ui(
                                    egui::vec2(ui.available_width(), cell_height),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(group)
                                                .color(egui::Color32::from_rgb(120, 170, 245))
                                                .strong(),
                                        );
                                    },
                                );
                                continue;
                            }
                            ui.horizontal(|ui| {
                                for &i in entries {
                                    self.item(
                                        ui,
                                        i,
                                        &mut acts,
                                        &mut thumbs_wanted,
                                        &mut item_rects,
                                    );
                                }
                            });
                        }
                    });
                self.update_mouse_selection(ctx, selection_area, &item_rects, &mut acts);
            }
                    });

        if let Some((kind, mut text)) = self.ask.take() {
            let (mut ok, mut close) = (false, false);
            let title = match kind {
                Ask::Folder => "New folder",
                Ask::File => "New file",
                Ask::Rename => "Rename",
                Ask::Delete => "Delete",
                Ask::Props => "Properties",
            };
            egui::Window::new(title)
                .resizable(false)
                .min_width(320.0)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    match kind {
                        Ask::Delete => {
                            ui.label(format!(
                                "Move {} item(s) to the recycle bin?",
                                self.sel.len()
                            ));
                        }
                        Ask::Props => {
                            ui.label(&text);
                        }
                        _ => {
                            ui.label("Name");
                            let r = ui.text_edit_singleline(&mut text);
                            ok = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                            if !ok {
                                r.request_focus();
                            }
                        }
                    }
                    ui.horizontal(|ui| {
                        ok |= ui.button("OK").clicked();
                        close = ui.button("Cancel").clicked();
                    });
                });
            if ok {
                self.confirm(ctx, kind, text)
            } else if !close {
                self.ask = Some((kind, text))
            }
        }
        self.show_props(ctx);
        #[cfg(windows)]
        self.drag_out(ctx, frame);
        self.drag_and_drop(ctx);
        self.thumbs.update(ctx);
        self.show_wheel(ctx, &mut acts);
        self.theme_wheel(ctx, frame);
        explorer::resize_edges(ctx);
        for a in acts {
            self.act(ctx, a);
        }
    }
}

/// Asks Windows 11 to round the borderless window.
#[cfg(windows)]
fn round_corners(cc: &eframe::CreationContext) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const u32, size: u32) -> i32;
    }
    if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
        let round: u32 = 2;
        unsafe { DwmSetWindowAttribute(h.hwnd.get(), 33, &round, 4) };
    }
}

fn main() -> eframe::Result {
    let folder_rgba = image::load_from_memory(include_bytes!("../assets/folder-icon.png"))
        .expect("bundled folder icon must be a valid image")
        .to_rgba8();
    let (icon_width, icon_height) = folder_rgba.dimensions();
    let window_icon = egui::IconData {
        rgba: folder_rgba.as_raw().clone(),
        width: icon_width,
        height: icon_height,
    };
    eframe::run_native(
        "Felulu",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_decorations(false)
                .with_transparent(true)
                .with_icon(Arc::new(window_icon))
                .with_inner_size([1072.0, 508.0])
                .with_min_inner_size([760.0, 420.0]),
            centered: true,
            ..Default::default()
        },
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            theme::load();
            let folder_icon = cc.egui_ctx.load_texture(
                "folder-icon",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon_width as usize, icon_height as usize],
                    folder_rgba.as_raw(),
                ),
                Default::default(),
            );
            #[cfg(windows)]
            round_corners(cc);
            #[cfg(windows)]
            let blur = theme::glass(cc);
            let mut app = App {
                places: places(),
                editing: false,
                tabs: vec![Tab {
                    dir: home(),
                    gallery: false,
                    this_pc: false,
                    back: vec![],
                    fwd: vec![],
                }],
                tab: 0,
                items: vec![],
                sel: vec![],
                clip: (vec![], false),
                undo: vec![],
                ask: None,
                path: String::new(),
                query: String::new(),
                status: {
                    #[cfg(windows)]
                    {
                        blur.err().map(|e| e.to_string()).unwrap_or_default()
                    }

                    #[cfg(not(windows))]
                    {
                        String::new()
                    }
                },
                hidden: false,
                view: ViewMode::Details,
                group_by: GroupBy::DateModified,
                columns: vec![
                    Column::Name,
                    Column::DateModified,
                    Column::Type,
                    Column::Size,
                ],
                show_extensions: true,
                sort: Sort::Name,
                desc: false,
                job: None,
                search: None,
                done: Default::default(),
                total: Default::default(),
                cancel: Default::default(),
                seen: None,
                checked: Instant::now(),
                thumbs: views::Thumbs::new(&cc.egui_ctx),
                folder_icon,
                pill: 0,
                wheel: None,
                ctx: cc.egui_ctx.clone(),
                gen: 0,
                layout: Default::default(),
                selected: None,
                listing: None,
                listed: PathBuf::new(),
                timing: String::new(),
                dragged_out: None,
                props: None,
                widths: [0.42, 0.20, 0.13, 0.11, 0.18, 0.18, 0.09],
                navigation: true,
                details: true,
                themes: None,
            };
            app.load();
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::{date_group_for, display_name, group_name, type_text, Entry, GroupBy};
    use std::path::PathBuf;

    #[test]
    fn groups_modified_dates_like_explorer() {
        let today = (2026, 12, 30, 0, 0);
        assert_eq!(date_group_for((2026, 12, 30), today), "Today");
        assert_eq!(date_group_for((2026, 12, 29), today), "Yesterday");
        assert_eq!(date_group_for((2026, 12, 22), today), "Last week");
        assert_eq!(date_group_for((2026, 12, 16), today), "Earlier this month");
        assert_eq!(date_group_for((2026, 11, 30), today), "Earlier this year");
        assert_eq!(date_group_for((2025, 12, 30), today), "Older");
        assert_eq!(date_group_for((2027, 1, 1), today), "Future");
    }

    #[test]
    fn file_display_and_group_metadata_are_explorer_friendly() {
        let entry = Entry {
            path: PathBuf::from("report.pdf"),
            name: "report.pdf".into(),
            dir: false,
            hidden: false,
            size: 25_000,
            time: None,
            created: None,
            accessed: None,
        };
        assert_eq!(display_name(&entry, false), "report");
        assert_eq!(display_name(&entry, true), "report.pdf");
        assert_eq!(type_text(&entry), "PDF file");
        let today = (2026, 12, 30, 0, 0);
        assert_eq!(group_name(&entry, GroupBy::Type, today), "PDF file");
        assert_eq!(group_name(&entry, GroupBy::Size, today), "1 KB to 1 MB");
    }
}
