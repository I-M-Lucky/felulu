//! The radial menu: spring motion over a blurred snapshot of the window.
use crate::{convert, Act, App, Ask};
use eframe::egui::{self, epaint::Vertex, pos2, vec2, Align2, Color32, FontId, Key, Pos2, Sense, Shape, Stroke};
use egui_phosphor::regular as ic;
use std::{f32::consts::TAU, path::PathBuf};

const OUTER: f32 = 164.0;
const INNER: f32 = 60.0;
const ACCENT: Color32 = Color32::from_rgb(250, 209, 34);

#[derive(Clone, Copy, Default)]
struct Spring { x: f32, v: f32 }
impl Spring {
    fn step(&mut self, to: f32, dt: f32, stiffness: f32, damping: f32) {
        for _ in 0..4 {
            self.v += ((to - self.x) * stiffness - self.v * damping) * dt / 4.0;
            self.x += self.v * dt / 4.0;
        }
    }
}

#[derive(Clone)]
enum Pick { Act(fn() -> Act), Convert, To(&'static str) }
struct Slice { label: &'static str, icon: &'static str, on: bool, pick: Pick }

pub struct Wheel {
    center: Pos2,
    files: Vec<PathBuf>,
    formats: bool,
    swap: bool,
    closing: bool,
    open: Spring,
    fade: Spring,
    pop: [Spring; 12],
    focus: Option<usize>,
    shot: Option<egui::TextureHandle>,
    born: f64,
}

impl Wheel {
    pub fn new(ctx: &egui::Context, center: Pos2, files: Vec<PathBuf>) -> Self {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        Wheel {
            center, files, formats: false, swap: false, closing: false,
            open: Default::default(), fade: Default::default(), pop: Default::default(),
            focus: None, shot: None, born: ctx.input(|i| i.time),
        }
    }
}

/// A small, box blurred copy of the window. Stretching it back up smooths it further.
fn blur(img: &egui::ColorImage) -> egui::ColorImage {
    const F: usize = 2;
    let [w, h] = img.size;
    let (sw, sh) = ((w / F).max(1), (h / F).max(1));
    let mut px = vec![[0u32; 3]; sw * sh];
    for y in 0..sh * F {
        for x in 0..sw * F {
            if x >= w || y >= h { continue; }
            let c = img.pixels[y * w + x];
            let under = 255 - c.a() as u32;
            let p = &mut px[(y / F) * sw + x / F];
            for (i, base) in [34u32, 34, 42].iter().enumerate() {
                p[i] += c[i] as u32 + base * under / 255;
            }
        }
    }
    px.iter_mut().for_each(|p| p.iter_mut().for_each(|c| *c /= (F * F) as u32));
    for pass in 0..2 {
        let src = px.clone();
        for y in 0..sh {
            for x in 0..sw {
                let mut sum = [0u32; 3];
                for d in 0..3usize {
                    let (xx, yy) = if pass % 2 == 0 {
                        ((x + d).saturating_sub(1).min(sw - 1), y)
                    } else {
                        (x, (y + d).saturating_sub(1).min(sh - 1))
                    };
                    for i in 0..3 { sum[i] += src[yy * sw + xx][i]; }
                }
                px[y * sw + x] = sum.map(|c| c / 3);
            }
        }
    }
    egui::ColorImage {
        size: [sw, sh],
        pixels: px.iter().map(|p| Color32::from_rgb(p[0] as u8, p[1] as u8, p[2] as u8)).collect(),
    }
}

/// An annular slice with rounded corners: (triangles, outline).
fn sector(c: Pos2, r0: f32, r1: f32, from: f32, to: f32, gap: f32) -> (Vec<u32>, Vec<Pos2>) {
    const N: usize = 24;
    let corner = 9.0_f32.min((r1 - r0) / 3.0);
    let edge = |outer: bool, k: usize| {
        let base = if outer { r1 } else { r0 };
        let pad = gap / 2.0 / base;
        let (a, b) = (from + pad, to - pad);
        // Cosine spacing puts more points in the corners.
        let t = 0.5 - 0.5 * (std::f32::consts::PI * k as f32 / N as f32).cos();
        let angle = a + (b - a) * t;
        let near = ((angle - a).min(b - angle) * base).clamp(0.0, corner);
        let cut = corner - (corner * corner - (corner - near).powi(2)).max(0.0).sqrt();
        let r = if outer { r1 - cut } else { r0 + cut };
        c + r * vec2(angle.cos(), angle.sin())
    };
    let outline: Vec<Pos2> = (0..=N).map(|k| edge(true, k)).chain((0..=N).rev().map(|k| edge(false, k))).collect();
    let last = 2 * N as u32 + 1;
    let tris = (0..N as u32).flat_map(|k| [k, k + 1, last - k, k + 1, last - k - 1, last - k]).collect();
    (tris, outline)
}

fn mesh(points: &[Pos2], tris: &[u32], tex: egui::TextureId, color: Color32, screen: Option<egui::Rect>) -> Shape {
    let mut m = egui::Mesh::with_texture(tex);
    m.vertices = points.iter().map(|&pos| Vertex {
        pos,
        uv: screen.map_or(egui::epaint::WHITE_UV, |s| pos2(pos.x / s.width(), pos.y / s.height())),
        color,
    }).collect();
    m.indices = tris.to_vec();
    Shape::mesh(m)
}

impl App {
    fn slices(&self, w: &Wheel) -> Vec<Slice> {
        let s = |label, icon, on, pick| Slice { label, icon, on, pick };
        if w.formats {
            return convert::FORMATS.iter().map(|&(label, to)| {
                s(label, "", w.files.iter().all(|f| f.is_file() && convert::can(f, to)), Pick::To(to))
            }).collect();
        }
        let tab = &self.tabs[self.tab];
        let real = !tab.gallery && !tab.this_pc;
        let zip = w.files.first().is_some_and(|f| convert::ext(f) == "zip");
        let files = w.files.iter().all(|f| f.is_file());
        vec![
            s("Convert", ic::ARROWS_CLOCKWISE, files, Pick::Convert),
            s("Copy", ic::COPY, true, Pick::Act(|| Act::Copy(false))),
            s("Cut", ic::SCISSORS, true, Pick::Act(|| Act::Copy(true))),
            s("Paste", ic::CLIPBOARD, real, Pick::Act(|| Act::Paste)),
            s("Rename", ic::TEXTBOX, true, Pick::Act(|| Act::Ask(Ask::Rename))),
            s("Delete", ic::TRASH, true, Pick::Act(|| Act::Ask(Ask::Delete))),
            s("Zip", ic::FILE_ARCHIVE, real, Pick::Act(|| Act::Zip)),
            s("Extract", ic::EXPORT, real && zip, Pick::Act(|| Act::Unzip)),
            s("Properties", ic::WRENCH, true, Pick::Act(|| Act::Ask(Ask::Props))),
        ]
    }

    pub(crate) fn show_wheel(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        let Some(mut w) = self.wheel.take() else { return };
        let (dt, now) = ctx.input(|i| (i.stable_dt.min(1.0 / 30.0), i.time));
        if w.shot.is_none() {
            let shot = ctx.input(|i| i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            }));
            w.shot = shot.map(|img| ctx.load_texture("wheel-blur", blur(&img), egui::TextureOptions::LINEAR));
        }
        ctx.request_repaint();
        // Draw nothing until the snapshot arrives, so the wheel is not in it.
        if w.shot.is_none() && now - w.born < 0.25 {
            self.wheel = Some(w);
            return;
        }
        let leaving = w.closing && !w.swap;
        w.open.step(if w.closing { 0.0 } else { 1.0 }, dt, if w.closing { 520.0 } else { 300.0 }, if w.closing { 46.0 } else { 23.0 });
        w.fade.step(if leaving { 0.0 } else { 1.0 }, dt, 220.0, 30.0);
        if w.swap && w.open.x < 0.04 {
            w.formats = !w.formats;
            w.swap = false;
            w.closing = false;
            w.open = Default::default();
            w.pop = Default::default();
            w.focus = None;
        }
        if leaving && w.fade.x < 0.02 {
            return;
        }

        let screen = ctx.screen_rect();
        let slices = self.slices(&w);
        let n = slices.len();
        let fade = w.fade.x.clamp(0.0, 1.0);
        let p = w.open.x.max(0.0);
        let alpha = p.min(1.0);
        let r = OUTER + 16.0;
        let center = pos2(
            w.center.x.clamp(r, (screen.width() - r).max(r)),
            w.center.y.clamp(r, (screen.height() - r).max(r)),
        );
        let step = TAU / n as f32;
        let start = -TAU / 4.0 - step / 2.0;

        egui::Area::new("wheel".into()).order(egui::Order::Foreground).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
            let input = ui.allocate_response(screen.size(), Sense::click());
            let painter = ui.painter();
            let tex = w.shot.as_ref().map(|t| t.id());
            if let Some(id) = tex {
                let uv = egui::Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.image(id, screen, uv, Color32::from_white_alpha((fade * 255.0) as u8));
            }
            painter.rect_filled(screen, 10.0, Color32::from_black_alpha((fade * 16.0) as u8));

            let pointer = ctx.input(|i| i.pointer.hover_pos());
            let under = pointer.and_then(|at| {
                let d = at - center;
                (d.length() > INNER && d.length() < OUTER + 14.0)
                    .then(|| (((d.angle() - start).rem_euclid(TAU) / step) as usize).min(n - 1))
            });
            if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                w.focus = under;
            }
            let (next, prev, enter, esc) = ctx.input(|i| (
                i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::Enter), i.key_pressed(Key::Escape),
            ));
            if next { w.focus = Some(w.focus.map_or(0, |f| (f + 1) % n)); }
            if prev { w.focus = Some(w.focus.map_or(n - 1, |f| (f + n - 1) % n)); }

            // Soft halo that tightens as the wheel comes into focus.
            let scale = 0.55 + 0.45 * p;
            let spin = (1.0 - p) * -0.7;
            for k in 1..=6 {
                let spread = k as f32 * (3.0 + (1.0 - alpha) * 9.0);
                painter.circle_filled(center, OUTER * scale + spread, Color32::from_black_alpha((alpha * 11.0) as u8));
            }

            for (i, slice) in slices.iter().enumerate() {
                let hot = w.focus == Some(i) && slice.on && !w.closing;
                w.pop[i].step(if hot { 1.0 } else { 0.0 }, dt, 420.0, 24.0);
                let pop = w.pop[i].x;
                // The focused slice widens and its neighbours make room.
                let widen = |j: usize| w.pop[j % n].x * 0.07;
                let from = start + spin + i as f32 * step - widen(i) + widen(i + n - 1);
                let to = start + spin + (i + 1) as f32 * step + widen(i) - widen(i + 1);
                let (r0, r1) = ((INNER + 6.0) * scale, (OUTER + pop * 12.0) * scale);
                let (tris, line) = sector(center, r0, r1, from, to, 5.0);
                if let Some(id) = tex {
                    painter.add(mesh(&line, &tris, id, Color32::from_white_alpha((alpha * 255.0) as u8), Some(screen)));
                }
                let mix = pop.clamp(0.0, 1.0);
                let glass = Color32::from_rgba_unmultiplied(28, 28, 36, 205);
                let lerp = |a: u8, b: u8| ((a as f32 + (b as f32 - a as f32) * mix) * alpha) as u8;
                let tint = Color32::from_rgba_premultiplied(
                    lerp(glass.r(), ACCENT.r()), lerp(glass.g(), ACCENT.g()),
                    lerp(glass.b(), ACCENT.b()), lerp(glass.a(), 255),
                );
                painter.add(mesh(&line, &tris, egui::TextureId::default(), tint, None));
                painter.add(Shape::closed_line(line, Stroke::new(1.0_f32, Color32::from_white_alpha((alpha * 48.0) as u8))));

                let mid = (from + to) / 2.0;
                let at = center + (r0 + r1) / 2.0 * vec2(mid.cos(), mid.sin());
                let ink = if mix > 0.5 { Color32::from_rgb(28, 26, 20) } else if slice.on { Color32::WHITE } else { Color32::from_white_alpha(70) };
                let ink = ink.gamma_multiply(alpha);
                if slice.icon.is_empty() {
                    painter.text(at, Align2::CENTER_CENTER, slice.label, FontId::proportional(13.0 + mix * 1.5), ink);
                } else {
                    painter.text(at - vec2(0.0, 8.0), Align2::CENTER_CENTER, slice.icon, FontId::proportional(20.0 + mix * 3.0), ink);
                    painter.text(at + vec2(0.0, 13.0), Align2::CENTER_CENTER, slice.label, FontId::proportional(11.5), ink);
                }
            }

            // Hub: the current format, or back to the actions.
            let hub = (INNER - 2.0) * scale;
            painter.circle(center, hub, Color32::from_black_alpha((alpha * 120.0) as u8), Stroke::new(1.0_f32, Color32::from_white_alpha((alpha * 50.0) as u8)));
            let focused = w.focus.and_then(|f| slices.get(f));
            let name = w.files[0].file_name().unwrap_or_default().to_string_lossy();
            let title = match focused {
                Some(s) => s.label.to_string(),
                None if w.files.len() > 1 => format!("{} items", w.files.len()),
                None if w.files[0].is_dir() => "Folder".into(),
                None => convert::ext(&w.files[0]).to_uppercase(),
            };
            let note: String = match focused {
                Some(s) if !s.on => "Not available".into(),
                _ if w.formats && focused.is_none() => "Back".into(),
                _ if name.chars().count() > 13 => name.chars().take(12).chain(['…']).collect(),
                _ => name.into_owned(),
            };
            let ink = Color32::WHITE.gamma_multiply(alpha);
            painter.text(center - vec2(0.0, 7.0), Align2::CENTER_CENTER, title, FontId::proportional(16.0), ink);
            painter.text(center + vec2(0.0, 13.0), Align2::CENTER_CENTER, note, FontId::proportional(11.0), ink.gamma_multiply(0.65));

            if w.closing || p < 0.6 {
                return;
            }
            let distance = input.interact_pointer_pos().map(|at| at.distance(center));
            let mut chosen = None;
            if input.clicked() {
                match distance {
                    Some(d) if d <= INNER => {
                        if w.formats { w.swap = true; }
                        w.closing = true;
                    }
                    Some(d) if d < OUTER + 14.0 => chosen = under,
                    _ => w.closing = true,
                }
            }
            if enter { chosen = w.focus; }
            if esc || input.secondary_clicked() { w.closing = true; }
            if let Some(slice) = chosen.and_then(|i| slices.get(i)).filter(|s| s.on) {
                w.closing = true;
                match slice.pick {
                    Pick::Act(make) => acts.push(make()),
                    Pick::Convert => w.swap = true,
                    Pick::To(to) => acts.push(Act::Convert(w.files.clone(), to)),
                }
            }
        });
        self.wheel = Some(w);
    }
}
