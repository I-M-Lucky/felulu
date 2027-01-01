//! Home, This PC and Gallery.
use super::*;
use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Rect, RichText, Rounding, Ui};
use std::collections::{HashMap, HashSet};
use std::sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc, Condvar, Mutex};

type Queue = Arc<(Mutex<(Vec<PathBuf>, HashSet<PathBuf>)>, Condvar)>;

#[cfg(windows)]
fn shell_image(path: &Path, flags: u32) -> Option<egui::ColorImage> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }
    #[repr(C)]
    struct ImageFactoryVtable {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_image: unsafe extern "system" fn(*mut c_void, Size, u32, *mut isize) -> i32,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pixels_per_meter: i32,
        y_pixels_per_meter: i32,
        colors_used: u32,
        colors_important: u32,
    }
    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
        fn CoUninitialize();
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHCreateItemFromParsingName(
            path: *const u16,
            bind_context: *mut c_void,
            iid: *const Guid,
            item: *mut *mut c_void,
        ) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetDC(window: isize) -> isize;
        fn ReleaseDC(window: isize, dc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetDIBits(
            dc: isize,
            bitmap: isize,
            start: u32,
            lines: u32,
            bits: *mut c_void,
            info: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
        fn DeleteObject(object: isize) -> i32;
    }

    const IID_SHELL_ITEM_IMAGE_FACTORY: Guid = Guid {
        data1: 0xbcc18b79,
        data2: 0xba16,
        data3: 0x442f,
        data4: [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b],
    };
    #[repr(C)]
    struct Bitmap {
        kind: i32,
        width: i32,
        height: i32,
        stride: i32,
        planes: u16,
        bits_pixel: u16,
        bits: *mut c_void,
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetObjectW(object: isize, size: i32, out: *mut c_void) -> i32;
    }

    unsafe {
        let init = CoInitializeEx(ptr::null_mut(), 0);
        if init < 0 {
            return None;
        }
        let mut item = ptr::null_mut();
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let created = SHCreateItemFromParsingName(
            wide.as_ptr(),
            ptr::null_mut(),
            &IID_SHELL_ITEM_IMAGE_FACTORY,
            &mut item,
        );
        if created < 0 || item.is_null() {
            CoUninitialize();
            return None;
        }
        let factory = *(item as *mut *const ImageFactoryVtable);
        let mut bitmap = 0isize;
        let result = ((*factory).get_image)(
            item,
            Size {
                cx: 256,
                cy: 256,
            },
            flags,
            &mut bitmap,
        );
        let _ = ((*factory).release)(item);
        if result < 0 || bitmap == 0 {
            CoUninitialize();
            return None;
        }

        // The thumbnail keeps the picture's shape, so ask how big it really is.
        let mut shape: Bitmap = std::mem::zeroed();
        let got = GetObjectW(bitmap, std::mem::size_of::<Bitmap>() as i32, (&mut shape as *mut Bitmap).cast());
        if got == 0 || shape.width <= 0 || shape.height == 0 {
            DeleteObject(bitmap);
            CoUninitialize();
            return None;
        }
        let (width, height) = (shape.width as usize, shape.height.unsigned_abs() as usize);
        let dc = GetDC(0);
        if dc == 0 {
            DeleteObject(bitmap);
            CoUninitialize();
            return None;
        }
        let mut info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: width as i32,
                height: -(height as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: (width * height * 4) as u32,
                x_pixels_per_meter: 0,
                y_pixels_per_meter: 0,
                colors_used: 0,
                colors_important: 0,
            },
            colors: [0],
        };
        let mut bgra = vec![0u8; width * height * 4];
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            bgra.as_mut_ptr().cast(),
            &mut info,
            0,
        );
        ReleaseDC(0, dc);
        DeleteObject(bitmap);
        CoUninitialize();
        if rows == 0 {
            return None;
        }
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        if bgra.chunks_exact(4).all(|p| p[3] == 0) {
            bgra.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        // Shell bitmaps have premultiplied alpha.
        Some(egui::ColorImage {
            size: [width, height],
            pixels: bgra.chunks_exact(4).map(|p| egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect(),
        })
    }
}

#[cfg(not(windows))]
fn shell_image(_: &Path, _: u32) -> Option<egui::ColorImage> {
    None
}

/// The large picture, and a copy shrunk for list rows so it stays sharp.
pub struct Thumb {
    pub(super) big: egui::TextureHandle,
    small: egui::TextureHandle,
}

fn shrink(img: &egui::ColorImage, side: u32) -> egui::ColorImage {
    let raw = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    let Some(full) = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, raw) else {
        return img.clone();
    };
    // Square crop for photos and videos; icons are already square.
    let t = image::DynamicImage::ImageRgba8(full)
        .resize_to_fill(side, side, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    egui::ColorImage {
        size: [side as usize; 2],
        pixels: t.pixels().map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect(),
    }
}

/// The blank page Windows shows for a file type that no program has claimed.
fn generic_icon() -> Option<&'static egui::ColorImage> {
    static PAGE: std::sync::OnceLock<Option<egui::ColorImage>> = std::sync::OnceLock::new();
    PAGE.get_or_init(|| {
        let p = std::env::temp_dir().join("felulu.no-such-type");
        let _ = std::fs::write(&p, []);
        shell_image(&p, 0x04).map(trim)
    })
    .as_ref()
}

fn badge(painter: &egui::Painter, rect: Rect, path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else { return false };
    let ext: String = ext.chars().take(4).collect::<String>().to_uppercase();
    let (r, g, b) = match ext.as_str() {
        "SQL" => (214, 112, 40),
        "DB" | "SQLI" => (52, 130, 190),
        "LOG" => (110, 116, 130),
        "ENV" | "INI" | "CFG" | "CONF" => (128, 98, 190),
        "YAML" | "YML" | "XML" => (190, 70, 100),
        "CSV" => (46, 140, 90),
        _ => (80, 100, 160),
    };
    let side = rect.width().min(rect.height());
    let chip = Rect::from_center_size(rect.center(), vec2(side, side * 0.78));
    painter.rect_filled(chip, side * 0.16, Color32::from_rgb(r, g, b));
    let size = side * if ext.len() > 3 { 0.30 } else { 0.38 };
    painter.text(chip.center(), Align2::CENTER_CENTER, ext, FontId::proportional(size), Color32::WHITE);
    true
}

/// Background thumbnail decoder; only what is on screen is queued.
pub struct Thumbs {
    pub(super) map: HashMap<PathBuf, Option<Thumb>>,
    queue: Queue,
    want: std::cell::RefCell<Vec<PathBuf>>,
    order: std::collections::VecDeque<PathBuf>,
    /// List icon size in real pixels, following the screen's scaling.
    small: Arc<AtomicU32>,
    rx: mpsc::Receiver<(PathBuf, Option<(egui::ColorImage, egui::ColorImage)>)>,
}

/// Crops and scales to the tile shape.
fn fill(img: image::DynamicImage) -> egui::ColorImage {
    let t = img.resize_to_fill(384, 219, image::imageops::FilterType::Triangle).to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw())
}

/// Windows centres small icons on a big empty canvas; cut that away so every icon has the same size.
fn trim(img: egui::ColorImage) -> egui::ColorImage {
    let [w, h] = img.size;
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (i, p) in img.pixels.iter().enumerate() {
        if p.a() > 12 {
            (left, right) = (left.min(i % w), right.max(i % w + 1));
            (top, bottom) = (top.min(i / w), bottom.max(i / w + 1));
        }
    }
    if right <= left || bottom <= top {
        return img;
    }
    let side = (right - left).max(bottom - top);
    let mut out = egui::ColorImage::new([side, side], Color32::TRANSPARENT);
    let (dx, dy) = ((side - (right - left)) / 2, (side - (bottom - top)) / 2);
    for y in top..bottom {
        for x in left..right {
            out.pixels[(y - top + dy) * side + x - left + dx] = img.pixels[y * w + x];
        }
    }
    out
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let queue: Queue = Default::default();
        let small = Arc::new(AtomicU32::new(24));
        let (tx, rx) = mpsc::channel();
        for _ in 0..3 {
            let (q, tx, ctx, small) = (queue.clone(), tx.clone(), ctx.clone(), small.clone());
            std::thread::spawn(move || loop {
                let p = {
                    let mut g = q.0.lock().unwrap();
                    while g.0.is_empty() {
                        g = q.1.wait(g).unwrap();
                    }
                    let p = g.0.remove(0);
                    if !g.1.insert(p.clone()) {
                        continue;
                    }
                    p
                };
                // Windows' own thumbnail cache first; decode the picture only if that has nothing.
                let picture = crate::is_image(&p);
                let img = if picture || theme::is_video(&p) {
                    // Cropped to the Gallery tile shape.
                    shell_image(&p, 0x08)
                        .and_then(|i| {
                            let raw = i.pixels.iter().flat_map(|c| c.to_array()).collect();
                            image::RgbaImage::from_raw(i.size[0] as u32, i.size[1] as u32, raw)
                        })
                        .map(|i| fill(image::DynamicImage::ImageRgba8(i)))
                        .or_else(|| picture.then(|| image::open(&p).ok().map(fill)).flatten())
                } else {
                    // A preview if Windows has one, else the real icon (program logos included).
                    shell_image(&p, 0x08).or_else(|| {
                        shell_image(&p, 0x04).map(trim).filter(|i| Some(i) != generic_icon())
                    })
                };
                let img = img.map(|i| {
                    let s = shrink(&i, small.load(Relaxed));
                    (i, s)
                });
                if tx.send((p, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Self {
            map: HashMap::new(),
            order: Default::default(),
            want: Default::default(),
            queue,
            rx,
            small,
        }
    }

    /// Draws the picture or icon for `path` inside `rect`, keeping its shape; asks for it if missing.
    pub(super) fn paint(&self, painter: &egui::Painter, rect: Rect, path: &Path) -> bool {
        self.want.borrow_mut().push(path.to_path_buf());
        let t = match self.map.get(path) {
            Some(Some(t)) if rect.width() <= 32.0 => &t.small,
            Some(Some(t)) => &t.big,
            // Loaded, and Windows had nothing better than a blank page.
            Some(None) => return badge(painter, rect, path),
            None => return false,
        };
        let size = t.size_vec2();
        let mut uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        let mut fit = size * (rect.width() / size.x).min(rect.height() / size.y);
        if size == egui::vec2(384.0, 219.0) {
            // Photos and videos are stored wide for Gallery: crop the sides to fill the space.
            let keep = (rect.width() / rect.height() * size.y / size.x).min(1.0);
            uv = Rect::from_min_max(egui::pos2(0.5 - keep / 2.0, 0.0), egui::pos2(0.5 + keep / 2.0, 1.0));
            fit = rect.size();
        }
        painter.image(t.id(), Rect::from_center_size(rect.center(), fit), uv, Color32::WHITE);
        true
    }

    pub(super) fn update(&mut self, ctx: &egui::Context) {
        self.small.store((24.0 * ctx.pixels_per_point()).round() as u32, Relaxed);
        let want = self.want.take();
        let mut g = self.queue.0.lock().unwrap();
        for (p, img) in self.rx.try_iter() {
            g.1.remove(&p);
            let t = img.map(|(big, small)| Thumb {
                big: ctx.load_texture("thumb", big, Default::default()),
                small: ctx.load_texture("thumb-small", small, Default::default()),
            });
            self.order.push_back(p.clone());
            self.map.insert(p, t);
            // Forget only the oldest ones.
            if self.order.len() > 600 {
                if let Some(old) = self.order.pop_front() {
                    self.map.remove(&old);
                }
            }
        }
        g.0 = want
            .into_iter()
            .filter(|p| !self.map.contains_key(p) && !g.1.contains(p))
            .collect();
        self.queue.1.notify_all();
    }
}

pub(super) fn local(t: SystemTime) -> (i64, u32, u32, u64, u64) {
    #[allow(unused_mut)]
    let mut s = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn FileTimeToLocalFileTime(a: *const u64, b: *mut u64) -> i32;
        }
        let (utc, mut l) = ((s + 11_644_473_600) * 10_000_000, 0u64);
        if unsafe { FileTimeToLocalFileTime(&utc, &mut l) } != 0 {
            s = l / 10_000_000 - 11_644_473_600;
        }
    }
    let z = (s / 86400) as i64 + 719468;
    let (era, doe) = (z / 146097, z % 146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        (doy - (153 * mp + 2) / 5 + 1) as u32,
        s / 3600 % 24,
        s / 60 % 60,
    )
}

/// Files from the Windows Recent folder, newest first.
pub fn recent() -> Vec<Entry> {
    let Some(data) = std::env::var_os("APPDATA") else {
        return vec![];
    };
    let mut links: Vec<Entry> =
        fs_ops::list(&PathBuf::from(data).join("Microsoft/Windows/Recent")).unwrap_or_default();
    links.sort_by(|a, b| b.time.cmp(&a.time));
    let target = |p: &Path| -> Option<PathBuf> {
        let b = fs::read(p).ok()?;
        let word =
            |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
        let flags = word(20)?;
        let mut at = 76;
        if flags & 1 != 0 {
            at += 2 + (word(at)? & 0xffff);
        }
        if flags & 2 == 0 || word(at + 8)? & 1 == 0 {
            return None;
        }
        let s = b.get(at + word(at + 16)?..)?;
        Some(
            String::from_utf8_lossy(s.split(|&c| c == 0).next()?)
                .into_owned()
                .into(),
        )
    };
    links
        .iter()
        .filter_map(|l| {
            let p = target(&l.path).filter(|p| p.is_file())?;
            let mut e = fs_ops::entry(p);
            e.time = l.time;
            Some(e)
        })
        .take(20)
        .collect()
}

fn disk(p: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                p: *const u16,
                a: *mut u64,
                total: *mut u64,
                free: *mut u64,
            ) -> i32;
        }
        let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        let (mut a, mut t, mut f) = (0, 0, 0);
        return (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut t, &mut f) } != 0)
            .then_some((a, t));
    }
    #[allow(unreachable_code)]
    {
        let _ = p;
        None
    }
}

pub fn folder(ui: &Ui, r: Rect, icon: &egui::TextureHandle) {
    let side = r.width().min(r.height());
    let square = Rect::from_center_size(r.center(), vec2(side, side));
    ui.painter().image(
        icon.id(),
        square,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn text(ui: &Ui, at: egui::Pos2, s: &str, size: f32, color: Color32, width: f32) {
    let clip = Rect::from_min_size(at - vec2(0.0, size), vec2(width, size * 2.0));
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .text(
            at,
            Align2::LEFT_CENTER,
            s,
            FontId::proportional(size),
            color,
        );
}

const INK: Color32 = Color32::from_rgb(232, 232, 238);
const DIM: Color32 = Color32::from_rgb(165, 165, 175);

impl App {
    pub(super) fn is_home(&self) -> bool {
        let t = &self.tabs[self.tab];
        !t.gallery && !t.this_pc && t.dir == home() && self.search.is_none()
    }

    fn row(&self, ui: &mut Ui, rect: Rect, i: usize, acts: &mut Vec<Act>) {
        let e = &self.items[i];
        let r = ui.interact(rect, ui.id().with(&e.path), Sense::click_and_drag());
        if self.sel.contains(&e.path) || r.hovered() {
            let a = if self.sel.contains(&e.path) { 40 } else { 18 };
            ui.painter()
                .rect_filled(rect, 6.0, Color32::from_black_alpha(a));
        }
        self.respond(r, i, acts);
    }

    pub(super) fn home_view(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let half = ui.available_width() / 2.0;
                let dirs: Vec<usize> = (0..self.items.len())
                    .filter(|&i| self.items[i].dir)
                    .collect();
                for pair in dirs.chunks(2) {
                    let (row, _) = ui.allocate_exact_size(vec2(half * 2.0, 64.0), Sense::hover());
                    for (n, &i) in pair.iter().enumerate() {
                        let c = Rect::from_min_size(
                            row.min + vec2(n as f32 * half, 0.0),
                            vec2(half - 8.0, 56.0),
                        );
                        self.row(ui, c, i, acts);
                        folder(
                            ui,
                            Rect::from_min_size(c.min + vec2(10.0, 9.0), vec2(44.0, 38.0)),
                            &self.folder_icon,
                        );
                        let e = &self.items[i];
                        text(
                            ui,
                            c.min + vec2(68.0, 20.0),
                            &e.name,
                            13.0,
                            INK,
                            half - 80.0,
                        );
                        text(
                            ui,
                            c.min + vec2(68.0, 38.0),
                            "Stored locally",
                            12.0,
                            DIM,
                            half - 80.0,
                        );
                    }
                }
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    for (n, label) in [
                        format!("{}  Recent", ic::CLOCK),
                        format!("{}  Favorites", ic::STAR),
                        format!("{}  Shared", ic::USERS),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let on = self.pill == n;
                        let color = if on { Color32::WHITE } else { INK };
                        let fill = if on {
                            Color32::from_gray(35)
                        } else {
                            Color32::from_black_alpha(18)
                        };
                        let b = egui::Button::new(RichText::new(label).color(color))
                            .fill(fill)
                            .rounding(16.0);
                        if ui.add_sized([112.0, 32.0], b).clicked() {
                            self.pill = n;
                        }
                    }
                });
                ui.add_space(12.0);
                if self.pill != 0 {
                    ui.label(if self.pill == 1 {
                        "No favorites yet"
                    } else {
                        "Nothing shared yet"
                    });
                    return;
                }
                let w = ui.available_width();
                let cols = [40.0, w * 0.42, w * 0.62, w * 0.84];
                let (h, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                for (x, s) in
                    cols.iter()
                        .zip(["Name", "Date accessed", "File location", "Activity"])
                {
                    text(ui, pos2(h.left() + x, h.center().y), s, 13.0, INK, w * 0.2);
                }
                for i in (0..self.items.len()).filter(|&i| !self.items[i].dir) {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
                    self.row(ui, r, i, acts);
                    let e = &self.items[i];
                    let y = r.center().y;
                    let spot = Rect::from_center_size(pos2(r.left() + 26.0, y), vec2(22.0, 22.0));
                    if e.dir || !self.thumbs.paint(ui.painter(), spot, &e.path) {
                        text(ui, pos2(r.left() + 14.0, y), theme::icon(&e.path, e.dir), 20.0, INK, 24.0);
                    }
                    text(
                        ui,
                        pos2(r.left() + 14.0, y),
                        theme::icon(&e.path, false),
                        20.0,
                        INK,
                        24.0,
                    );
                    text(
                        ui,
                        pos2(r.left() + cols[0], y),
                        &e.name,
                        12.0,
                        INK,
                        cols[1] - 52.0,
                    );
                    if let Some(t) = e.time {
                        let (yr, m, d, hh, mm) = local(t);
                        let when = format!(
                            "{m}/{d}/{yr} {}:{mm:02} {}",
                            (hh + 11) % 12 + 1,
                            if hh < 12 { "AM" } else { "PM" }
                        );
                        text(ui, pos2(r.left() + cols[1], y), &when, 12.0, DIM, w * 0.19);
                    }
                    let at = e.path.parent().map_or(String::new(), |p| {
                        p.strip_prefix(home()).unwrap_or(p).display().to_string()
                    });
                    text(ui, pos2(r.left() + cols[2], y), &at, 12.0, DIM, w * 0.21);
                }
            });
    }

    pub(super) fn this_pc_view(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        ui.label(
            RichText::new("Devices and drives")
                .size(15.0)
                .color(Color32::from_rgb(120, 170, 245)),
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 14.0);
            for i in 0..self.items.len() {
                let (c, _) = ui.allocate_exact_size(vec2(262.0, 68.0), Sense::hover());
                self.row(ui, c, i, acts);
                let p = ui.painter();
                let body = Rect::from_min_size(c.min + vec2(10.0, 34.0), vec2(42.0, 18.0));
                p.rect_filled(body, 3.0, Color32::from_gray(60));
                p.circle_filled(
                    body.min + vec2(7.0, 9.0),
                    2.0,
                    Color32::from_rgb(70, 220, 90),
                );
                for k in 0..4 {
                    let q = c.min + vec2(12.0 + (k % 2) as f32 * 9.0, 14.0 + (k / 2) as f32 * 9.0);
                    p.rect_filled(
                        Rect::from_min_size(q, vec2(8.0, 8.0)),
                        0.0,
                        Color32::from_rgb(0, 120, 215),
                    );
                }
                let e = &self.items[i];
                text(ui, c.min + vec2(64.0, 15.0), &e.name, 12.0, INK, 190.0);
                if let Some((free, total)) = disk(&e.path) {
                    let bar = Rect::from_min_size(c.min + vec2(64.0, 29.0), vec2(186.0, 12.0));
                    p.rect_filled(bar, 0.0, Color32::from_gray(225));
                    let mut used = bar;
                    used.set_width(bar.width() * (1.0 - free as f32 / total.max(1) as f32));
                    p.rect_filled(used, 0.0, Color32::from_rgb(0, 110, 200));
                    let gb = |n: u64| n / 1_073_741_824;
                    text(
                        ui,
                        c.min + vec2(64.0, 55.0),
                        &format!("{} GB free of {} GB", gb(free), gb(total)),
                        12.0,
                        DIM,
                        190.0,
                    );
                }
            }
        });
    }

    pub(super) fn gallery_view(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let gap = 12.0;
        let tw = ((ui.available_width() - 24.0 - gap * 2.0) / 3.0).max(60.0);
        let th = tw * 146.0 / 256.0;
        let layout = self.layout(&self.query.to_lowercase());
        let rows = &layout.months;
        let tall = |r: &(Option<String>, Vec<usize>)| if r.0.is_some() { 40.0 } else { th + gap };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, view| {
                let origin = ui.cursor().min;
                ui.set_height(rows.iter().map(&tall).sum());
                let mut y = 0.0;
                for row in rows {
                    let h = tall(row);
                    if y + h >= view.min.y && y <= view.max.y {
                        if let Some(title) = &row.0 {
                            text(ui, origin + vec2(8.0, y + 20.0), title, 14.0, INK, 300.0);
                        }
                        for (n, &i) in row.1.iter().enumerate() {
                            let c = Rect::from_min_size(
                                origin + vec2(8.0 + n as f32 * (tw + gap), y),
                                vec2(tw, th),
                            );
                            self.row(ui, c, i, acts);
                            let path = &self.items[i].path;
                            self.thumbs.want.borrow_mut().push(path.clone());
                            match self.thumbs.map.get(path) {
                                Some(Some(t)) => {
                                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                    let shape = egui::epaint::RectShape::filled(
                                        c,
                                        Rounding::same(4.0),
                                        Color32::WHITE,
                                    );
                                    ui.painter().add(egui::Shape::Rect(egui::epaint::RectShape {
                                        fill_texture_id: t.big.id(),
                                        uv,
                                        ..shape
                                    }));
                                }
                                state => {
                                    ui.painter()
                                        .rect_filled(c, 4.0, Color32::from_black_alpha(35));
                                    if state.is_some() {
                                        text(
                                            ui,
                                            c.center() - vec2(12.0, 0.0),
                                            ic::IMAGE,
                                            24.0,
                                            DIM,
                                            30.0,
                                        );
                                    }
                                }
                            }
                            if self.sel.contains(path) {
                                ui.painter().rect_stroke(
                                    c,
                                    4.0,
                                    egui::Stroke::new(2.0_f32, Color32::from_rgb(0, 95, 184)),
                                );
                            }
                        }
                    }
                    y += h;
                }
            });
    }
}
