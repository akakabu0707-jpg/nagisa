//! 見た目と動き。Windowsのことは何も知らないので、単体で絵にして確かめられる。
use crate::paint::{b, Art, Box4, Canvas, Ink, Type};
use std::rc::Rc;
use tiny_skia::Pixmap;

/// 窓の高さ。ほとんどは透明で、クリックは下の窓へ通り抜ける。
pub const TALL: f32 = 300.0;
/// Windows 11のタスクバーと同じ高さ
pub const BAR: f32 = 48.0;
const ISLE: f32 = 40.0;
const ICON: f32 = 28.0;
const REACH: f32 = 120.0;

const BASE: Ink = Ink(0x0d, 0x18, 0x1e, 0.9);
const TEXT: Ink = Ink(0xf0, 0xf5, 0xf6, 1.0);
const SOFT: Ink = Ink(0xa3, 0xb7, 0xbf, 1.0);
const MAIN: Ink = Ink(0x4c, 0xc9, 0xd9, 1.0);
const WARN: Ink = Ink(0xff, 0xc8, 0x57, 1.0);
const WHITE: Ink = Ink(255, 255, 255, 1.0);

#[derive(Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<Rc<Art>>,
    pub open: usize,
    pub active: bool,
    pub alert: bool,
}
#[derive(Clone)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub art: Option<Rc<Art>>,
    pub tint: Ink,
    pub playing: bool,
    /// 今の位置と長さ。長さが0なら分からない
    pub at: f32,
    pub len: f32,
}
#[derive(Clone, PartialEq)]
pub enum Card {
    Media,
    /// 残り秒数
    Confirm(u32),
    Notice(String, String),
}
pub struct Model {
    pub apps: Vec<App>,
    pub media: Option<Media>,
    pub cpu: f32,
    pub mem: f32,
    pub volume: Option<(f32, bool)>,
    pub date: String,
    pub time: String,
    /// タスクバーを置き換えているか、横に並べて試しているだけか
    pub replaced: bool,
    /// 元のタスクバーを一時的に出しているか
    pub peeking: bool,
    pub card: Option<Card>,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Start,
    App(String),
    Media,
    Prev,
    Play,
    Next,
    Volume,
    Stats,
    Clock,
    Peek,
    Replace,
    Keep,
    Revert,
    Close,
    Bar,
}

/// 行き過ぎずに止まるばね
#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub x: f32,
    v: f32,
    pub to: f32,
}
impl Spring {
    pub fn at(x: f32) -> Self {
        Spring { x, v: 0.0, to: x }
    }
    pub fn step(&mut self, dt: f32, stiff: f32, eps: f32) -> bool {
        let d = self.x - self.to;
        if d.abs() < eps && self.v.abs() < eps * 20.0 {
            *self = Spring::at(self.to);
            return false;
        }
        let e = (-stiff * dt).exp();
        let t = (self.v + stiff * d) * dt;
        self.v = (self.v - stiff * t) * e;
        self.x = self.to + (d + t) * e;
        true
    }
}

struct Slot {
    app: App,
    grow: Spring,
    hop: Option<f32>,
    here: bool,
}

pub struct Ui {
    slots: Vec<Slot>,
    mag: Spring,
    /// 最後にDockの上にあったときの、マウスの横位置
    last: f32,
    dock: (f32, f32),
    media_w: Spring,
    show_media: Option<Media>,
    /// 曲が変わった時刻。しばらく長く伸ばして曲名を見せる
    pub news: Option<std::time::Instant>,
    card: Option<Card>,
    card_t: Spring,
    pub hits: Vec<(Box4, Hit)>,
    pub lively: bool,
}

/// マウスの近くほど広がる地図。マウスの真下だけは動かないので、狙ったアイコンが逃げない。
fn stretch(u: f32, amount: f32) -> f32 {
    let c = u.clamp(-REACH, REACH);
    u + amount * (c / 2.0 + REACH / std::f32::consts::TAU * (std::f32::consts::PI * c / REACH).sin())
}
fn zoom(u: f32, amount: f32) -> f32 {
    let c = (u.abs() / REACH).min(1.0) * std::f32::consts::FRAC_PI_2;
    1.0 + amount * c.cos().powi(2)
}

fn isle(c: &mut Canvas, r: Box4, ink: Ink) {
    for (d, a) in [(6.0, 0.03), (3.5, 0.05), (1.5, 0.09)] {
        c.fill(b(r.x, r.y + 1.0, r.w, r.h).grow(d), r.h / 2.0 + d, Ink(0, 0, 0, a));
    }
    c.fill(r, r.h / 2.0, ink);
    c.edge(r, r.h / 2.0, 1.0, WHITE.a(0.1));
}
fn clock(s: f32) -> String {
    let s = s.max(0.0) as u32;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl Ui {
    pub fn new() -> Ui {
        Ui { slots: vec![], mag: Spring::default(), last: 0.0, dock: (0.0, 0.0), media_w: Spring::default(), show_media: None, news: None, card: None, card_t: Spring::default(), hits: vec![], lively: true }
    }
    pub fn sync(&mut self, apps: &[App]) {
        let first = self.slots.is_empty();
        let mut old: Vec<Option<Slot>> = std::mem::take(&mut self.slots).into_iter().map(Some).collect();
        for a in apps {
            let was = old.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.app.id == a.id)).and_then(Option::take);
            let mut s = was.unwrap_or(Slot { app: a.clone(), grow: Spring::at(if first { 1.0 } else { 0.0 }), hop: None, here: true });
            if a.open > 0 && s.app.open == 0 {
                s.hop = None;
            }
            s.app = a.clone();
            s.here = true;
            s.grow.to = 1.0;
            self.slots.push(s);
        }
        for mut s in old.into_iter().flatten() {
            s.here = false;
            s.grow.to = 0.0;
            self.slots.push(s);
        }
    }
    /// 押したアプリが起きるまで跳ねる
    pub fn hop(&mut self, id: &str) {
        if let Some(s) = self.slots.iter_mut().find(|s| s.app.id == id) {
            s.hop = Some(0.0);
        }
    }
    pub fn hit(&self, p: (f32, f32)) -> Option<&Hit> {
        self.hits.iter().rev().find(|(r, _)| r.has(p)).map(|(_, h)| h)
    }

    /// 1こま描く。まだ動いているものがあれば true。
    pub fn frame(&mut self, m: &Model, mouse: Option<(f32, f32)>, dt: f32, map: &mut Pixmap, text: &mut Type, scale: f32) -> bool {
        let dt = if self.lively { dt.min(0.034) } else { 10.0 };
        map.fill(tiny_skia::Color::TRANSPARENT);
        self.hits.clear();
        let wide = map.width() as f32 / scale;
        let cy = TALL - BAR / 2.0;
        let mut c = Canvas { map, text, s: scale, alpha: 1.0 };
        let mut busy = false;

        // Dock
        self.slots.retain(|s| s.here || s.grow.x > 0.02);
        for s in &mut self.slots {
            busy |= s.grow.step(dt, 20.0, 0.004);
            if let Some(t) = &mut s.hop {
                *t += dt;
                busy = true;
                if *t > 3.3 || !self.lively {
                    s.hop = None;
                }
            }
        }
        let count = 1.0 + self.slots.iter().map(|s| s.grow.x).sum::<f32>();
        let step = ((wide - 860.0) / count).clamp(30.0, 44.0);
        let total = count * step;
        let left = wide / 2.0 - total / 2.0;
        let over = mouse.filter(|p| p.1 > TALL - BAR - 8.0 && p.0 > self.dock.0 && p.0 < self.dock.1);
        if let Some(p) = over {
            self.last = p.0;
        }
        self.mag.to = over.is_some() as u8 as f32;
        busy |= self.mag.step(dt, 20.0, 0.004);
        let amount = if self.lively { 0.55 * self.mag.x } else { 0.0 };
        let last = self.last;
        let put = |x: f32| last + stretch(x - last, amount);
        self.dock = (put(left) - 7.0, put(left + total) + 7.0);
        let dock = b(self.dock.0, cy - ISLE / 2.0, self.dock.1 - self.dock.0, ISLE);
        isle(&mut c, dock, BASE);
        self.hits.push((dock, Hit::Bar));
        let mut at = left;
        let mut label = None;
        for i in 0..=self.slots.len() {
            let grow = if i == 0 { 1.0 } else { self.slots[i - 1].grow.x.clamp(0.0, 1.0) };
            let (from, to) = (put(at), put(at + step * grow));
            let k = zoom(at + step * grow / 2.0 - last, amount);
            at += step * grow;
            let mid = (from + to) / 2.0;
            let size = ICON * k * grow;
            let foot = cy + ICON / 2.0 - 2.0;
            let zone = b(from, cy - ISLE / 2.0 - 4.0, to - from, ISLE + 8.0);
            let on = mouse.is_some_and(|p| zone.has(p)) && over.is_some();
            if i == 0 {
                // 波
                for (n, a) in [(-0.12, 1.0), (0.16, 0.5)] {
                    let pts: Vec<_> = (0..=18).map(|j| {
                        let t = j as f32 / 18.0;
                        (mid + (t - 0.5) * size * 0.78, foot - size / 2.0 + size * n + (t * std::f32::consts::TAU * 1.5).sin() * size * 0.1)
                    }).collect();
                    c.line(&pts, 2.4 * k, MAIN.a(a));
                }
                self.hits.push((zone, Hit::Start));
                if on {
                    label = Some((mid, foot - size, "スタート".to_string()));
                }
                continue;
            }
            let s = &self.slots[i - 1];
            let up = s.hop.map_or(0.0, |t| (t * std::f32::consts::PI / 0.55).sin().abs() * 15.0 * (1.0 - t / 3.6));
            c.alpha = grow;
            let r = b(mid - size / 2.0, foot - size - up, size, size);
            match &s.app.icon {
                Some(a) => c.art(a, r, 0.0),
                None => {
                    c.fill(r, size * 0.24, MAIN.mix(BASE, 0.5).a(1.0));
                    let ch: String = s.app.name.chars().take(1).collect();
                    let w = c.text.width(&ch, size * 0.5 * scale, true) / scale;
                    c.write(&ch, mid - w / 2.0, foot - size / 2.0 - up, size * 0.5, true, TEXT);
                }
            }
            if s.app.open > 0 {
                let w = if s.app.active { 14.0 } else { 5.0 };
                let ink = if s.app.alert { WARN } else if s.app.active { MAIN } else { SOFT.a(0.8) };
                c.fill(b(mid - w / 2.0, cy + 14.5, w, 3.0), 1.5, ink);
            }
            c.alpha = 1.0;
            if s.here {
                self.hits.push((zone, Hit::App(s.app.id.clone())));
                if on {
                    label = Some((mid, foot - size, s.app.name.clone()));
                }
            }
        }

        // 再生中
        if let Some(n) = &m.media {
            let new = self.show_media.as_ref().is_none_or(|o| o.title != n.title || o.artist != n.artist);
            if new || self.show_media.as_ref().is_some_and(|o| !o.playing) && n.playing {
                self.news = Some(std::time::Instant::now());
            }
            self.show_media = Some(n.clone());
        }
        if self.news.is_some_and(|t| t.elapsed().as_secs_f32() > 4.5) {
            self.news = None;
        }
        let room = (dock.x - 24.0).min(320.0);
        if let Some(n) = &self.show_media {
            let near = mouse.is_some_and(|p| p.1 > TALL - BAR && p.0 > dock.x - 12.0 - self.media_w.x.max(40.0) && p.0 < dock.x - 6.0);
            let news = self.news.is_some() && n.playing;
            let tw = c.text.width(&n.title, 13.0 * scale, true) / scale;
            let aw = c.text.width(&n.artist, 11.0 * scale, false) / scale;
            self.media_w.to = if m.media.is_none() {
                0.0
            } else if news || near {
                (tw.max(aw) + 66.0).clamp(120.0, 320.0).min(room)
            } else if n.playing {
                (tw + 60.0).clamp(90.0, 190.0).min(room)
            } else {
                ISLE
            };
            busy |= self.media_w.step(dt, 15.0, 0.2);
            let w = self.media_w.x;
            if w > 8.0 {
                let r = b(dock.x - 10.0 - w, cy - ISLE / 2.0, w, ISLE);
                c.alpha = (w / ISLE).min(1.0);
                isle(&mut c, r, BASE.mix(Ink(n.tint.0, n.tint.1, n.tint.2, 0.92), 0.38));
                let art = b(r.x + 6.0, r.y + 6.0, 28.0, 28.0);
                match &n.art {
                    Some(a) => c.art(a, art, 9.0),
                    None => {
                        c.fill(art, 9.0, WHITE.a(0.14));
                        note(&mut c, art.mid(), 1.0, TEXT);
                    }
                }
                let inner = w - 60.0;
                if inner > 16.0 {
                    c.alpha *= ((inner - 16.0) / 40.0).clamp(0.0, 1.0);
                    let two = (((w - 200.0) / 50.0).clamp(0.0, 1.0)).max(if tw + 66.0 < 200.0 && (near || news) { 1.0 } else { 0.0 });
                    let two = if n.artist.is_empty() { 0.0 } else { two };
                    let t = c.text.fit(&n.title, 13.0 * scale, true, inner * scale + 6.0);
                    c.write(&t, art.x + 38.0, cy - 7.5 * two - 0.5, 13.0, true, TEXT);
                    if two > 0.0 {
                        let t = c.text.fit(&n.artist, 11.0 * scale, false, inner * scale + 6.0);
                        c.write(&t, art.x + 38.0, cy + 8.5, 11.0, false, SOFT.mix(TEXT, 0.35).a(two));
                    }
                }
                c.alpha = 1.0;
                if m.media.is_some() {
                    self.hits.push((r, Hit::Media));
                }
            } else if m.media.is_none() {
                self.show_media = None;
            }
        }

        // 右側
        let mut x = dock.x + dock.w + 10.0;
        let hot = |r: Box4, c: &mut Canvas| {
            if mouse.is_some_and(|p| r.has(p)) {
                c.fill(r.grow(-4.0), 16.0, WHITE.a(0.1));
            }
        };
        let r = b(x, cy - ISLE / 2.0, 140.0, ISLE);
        isle(&mut c, r, BASE);
        hot(r, &mut c);
        for (i, (v, name)) in [(m.cpu, "CPU"), (m.mem, "メモリ")].into_iter().enumerate() {
            let at = (r.x + 23.0 + i as f32 * 63.0, cy);
            c.ring(at, 9.0, 3.0, 1.0, WHITE.a(0.15));
            c.ring(at, 9.0, 3.0, v, if v > 0.9 { WARN } else { MAIN });
            c.write(name, at.0 + 15.0, cy - 7.0, 9.5, false, SOFT);
            c.write(&format!("{:.0}%", v * 100.0), at.0 + 15.0, cy + 6.0, 12.0, true, TEXT);
        }
        self.hits.push((r, Hit::Stats));
        x += r.w + 8.0;

        let dw = c.text.width(&m.date, 12.0 * scale, false) / scale;
        let tw = c.text.width(&m.time, 15.0 * scale, true) / scale;
        let vw = if m.volume.is_some() { 68.0 } else { 0.0 };
        let r = b(x, cy - ISLE / 2.0, vw + dw + tw + 40.0, ISLE);
        isle(&mut c, r, BASE);
        if let Some((v, mute)) = m.volume {
            let z = b(r.x, r.y, vw, ISLE);
            hot(z, &mut c);
            speaker(&mut c, (r.x + 23.0, cy), v, mute);
            c.write(&if mute { "消音".into() } else { format!("{:.0}", v * 100.0) }, r.x + 37.0, cy, if mute { 11.0 } else { 13.0 }, true, TEXT);
            self.hits.push((z, Hit::Volume));
        }
        let z = b(r.x + vw, r.y, r.w - vw, ISLE);
        hot(z, &mut c);
        c.write(&m.date, z.x + 15.0, cy + 0.5, 12.0, false, SOFT);
        c.write(&m.time, z.x + 24.0 + dw, cy, 15.0, true, TEXT);
        self.hits.push((z, Hit::Clock));
        x += r.w + 8.0;

        if m.replaced {
            let r = b(x, cy - ISLE / 2.0, ISLE, ISLE);
            isle(&mut c, r, if m.peeking { MAIN.mix(BASE, 0.35) } else { BASE });
            hot(r, &mut c);
            let d = if m.peeking { -1.0 } else { 1.0 };
            let (mx, my) = r.mid();
            c.line(&[(mx - 5.0, my + 2.5 * d), (mx, my - 2.5 * d), (mx + 5.0, my + 2.5 * d)], 1.9, TEXT);
            self.hits.push((r, Hit::Peek));
            if mouse.is_some_and(|p| r.has(p)) {
                label = Some((mx, cy - 16.0, if m.peeking { "タスクバーをしまう" } else { "元のタスクバーを出す" }.into()));
            }
        } else {
            let s = "置き換える";
            let w = c.text.width(s, 13.0 * scale, true) / scale + 32.0;
            let r = b(x, cy - ISLE / 2.0, w, ISLE);
            let on = mouse.is_some_and(|p| r.has(p));
            isle(&mut c, r, MAIN.mix(WHITE, if on { 0.25 } else { 0.0 }));
            c.write(s, r.x + 16.0, cy, 13.0, true, Ink(0x06, 0x22, 0x2a, 1.0));
            self.hits.push((r, Hit::Replace));
        }

        if let (Some((mid, top, name)), None) = (label, &m.card) {
            let name = c.text.fit(&name, 12.5 * scale, false, 300.0 * scale);
            let w = c.text.width(&name, 12.5 * scale, false) / scale + 22.0;
            let r = b((mid - w / 2.0).clamp(6.0, wide - w - 6.0), top - 40.0, w, 28.0);
            c.alpha = if self.lively && mid < dock.x + dock.w { self.mag.x.clamp(0.0, 1.0) } else { 1.0 };
            c.fill(r, 9.0, Ink(0x0d, 0x18, 0x1e, 0.96));
            c.edge(r, 9.0, 1.0, WHITE.a(0.12));
            c.write(&name, r.x + 11.0, r.y + 14.0, 12.5, false, TEXT);
            c.alpha = 1.0;
        }

        // 上に開くカード
        self.card_t.to = m.card.is_some() as u8 as f32;
        if let Some(k) = &m.card {
            if self.card.as_ref().is_some_and(|o| std::mem::discriminant(o) != std::mem::discriminant(k)) {
                self.card_t.x = 0.0;
            }
            self.card = Some(k.clone());
        }
        busy |= self.card_t.step(dt, 20.0, 0.004);
        let t = self.card_t.x.clamp(0.0, 1.0);
        if t < 0.01 && m.card.is_none() {
            self.card = None;
        }
        if let Some(k) = self.card.clone() {
            let low = TALL - BAR - 10.0 + (1.0 - t) * 16.0;
            c.alpha = t;
            match k {
                Card::Media => {
                    if let Some(n) = self.show_media.clone() {
                        let w = 372.0;
                        let mid = dock.x - 10.0 - self.media_w.x / 2.0;
                        let r = b((mid - w / 2.0).clamp(10.0, wide - w - 10.0), low - 140.0, w, 140.0);
                        plate(&mut c, r, BASE.mix(Ink(n.tint.0, n.tint.1, n.tint.2, 0.97), 0.34));
                        self.hits.push((r, Hit::Bar));
                        let art = b(r.x + 16.0, r.y + 16.0, 108.0, 108.0);
                        match &n.art {
                            Some(a) => c.art(a, art, 14.0),
                            None => {
                                c.fill(art, 14.0, WHITE.a(0.12));
                                note(&mut c, art.mid(), 2.6, TEXT);
                            }
                        }
                        let (x, w) = (art.x + 124.0, r.w - 156.0);
                        let s = c.text.fit(&n.title, 15.0 * scale, true, w * scale);
                        c.write(&s, x, r.y + 28.0, 15.0, true, TEXT);
                        let s = c.text.fit(&n.artist, 12.5 * scale, false, w * scale);
                        c.write(&s, x, r.y + 48.0, 12.5, false, SOFT.mix(TEXT, 0.4));
                        if n.len > 0.0 {
                            c.fill(b(x, r.y + 67.0, w, 4.0), 2.0, WHITE.a(0.18));
                            c.fill(b(x, r.y + 67.0, (w * (n.at / n.len).clamp(0.0, 1.0)).max(4.0), 4.0), 2.0, TEXT);
                            c.write(&clock(n.at), x, r.y + 82.0, 11.0, false, SOFT.mix(TEXT, 0.4));
                            let e = clock(n.len);
                            let ew = c.text.width(&e, 11.0 * scale, false) / scale;
                            c.write(&e, x + w - ew, r.y + 82.0, 11.0, false, SOFT.mix(TEXT, 0.4));
                        }
                        let (mx, my) = (x + w / 2.0, r.y + 106.0);
                        for (dx, h) in [(-50.0, Hit::Prev), (0.0, Hit::Play), (50.0, Hit::Next)] {
                            let z = b(mx + dx - 18.0, my - 18.0, 36.0, 36.0);
                            let on = mouse.is_some_and(|p| z.has(p));
                            if h == Hit::Play {
                                c.fill(z, 18.0, WHITE.a(if on { 1.0 } else { 0.92 }));
                                let ink = Ink(0x10, 0x1a, 0x20, 1.0);
                                if n.playing {
                                    c.fill(b(mx - 6.0, my - 7.0, 4.0, 14.0), 1.2, ink);
                                    c.fill(b(mx + 2.0, my - 7.0, 4.0, 14.0), 1.2, ink);
                                } else {
                                    c.shape(&[(mx - 4.5, my - 7.5), (mx + 8.0, my), (mx - 4.5, my + 7.5)], ink);
                                }
                            } else {
                                if on {
                                    c.fill(z, 18.0, WHITE.a(0.14));
                                }
                                let d = dx.signum();
                                let cx = mx + dx;
                                c.shape(&[(cx - 6.0 * d, my - 6.5), (cx + 4.0 * d, my), (cx - 6.0 * d, my + 6.5)], TEXT);
                                c.fill(b(cx + 5.5 * d - 1.2, my - 6.5, 2.4, 13.0), 1.0, TEXT);
                            }
                            self.hits.push((z, h));
                        }
                    }
                }
                Card::Confirm(left) => {
                    let r = b(wide / 2.0 - 220.0, low - 118.0, 440.0, 118.0);
                    plate(&mut c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
                    self.hits.push((r, Hit::Bar));
                    c.write("このまま使いますか？", r.x + 22.0, r.y + 28.0, 16.0, true, TEXT);
                    c.write(&format!("何もしなければ、{left}秒後に元のタスクバーへ戻ります"), r.x + 22.0, r.y + 52.0, 12.5, false, SOFT);
                    for (x, w, s, h) in [(22.0, 110.0, "使う", Hit::Keep), (142.0, 110.0, "元に戻す", Hit::Revert)] {
                        let z = b(r.x + x, r.y + 72.0, w, 32.0);
                        let on = mouse.is_some_and(|p| z.has(p));
                        let keep = h == Hit::Keep;
                        c.fill(z, 10.0, if keep { MAIN.mix(WHITE, on as u8 as f32 * 0.25) } else { WHITE.a(if on { 0.2 } else { 0.12 }) });
                        let tw = c.text.width(s, 13.5 * scale, true) / scale;
                        c.write(s, z.mid().0 - tw / 2.0, z.mid().1, 13.5, true, if keep { Ink(0x06, 0x22, 0x2a, 1.0) } else { TEXT });
                        self.hits.push((z, h));
                    }
                }
                Card::Notice(head, body) => {
                    let w = (c.text.width(&body, 12.5 * scale, false) / scale).max(c.text.width(&head, 15.0 * scale, true) / scale) + 84.0;
                    let r = b(wide / 2.0 - w / 2.0, low - 72.0, w, 72.0);
                    plate(&mut c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
                    self.hits.push((r, Hit::Bar));
                    c.write(&head, r.x + 22.0, r.y + 25.0, 15.0, true, TEXT);
                    c.write(&body, r.x + 22.0, r.y + 48.0, 12.5, false, SOFT);
                    let (mx, my) = (r.x + r.w - 26.0, r.y + 25.0);
                    c.line(&[(mx - 4.5, my - 4.5), (mx + 4.5, my + 4.5)], 1.7, SOFT);
                    c.line(&[(mx - 4.5, my + 4.5), (mx + 4.5, my - 4.5)], 1.7, SOFT);
                    self.hits.push((b(mx - 16.0, my - 16.0, 32.0, 32.0), Hit::Close));
                }
            }
        }
        busy
    }
}

fn plate(c: &mut Canvas, r: Box4, ink: Ink) {
    for (d, a) in [(10.0, 0.025), (6.0, 0.04), (3.0, 0.07), (1.0, 0.1)] {
        c.fill(b(r.x, r.y + 3.0, r.w, r.h).grow(d), 22.0 + d, Ink(0, 0, 0, a));
    }
    c.fill(r, 22.0, ink);
    c.edge(r, 22.0, 1.0, WHITE.a(0.12));
}
fn note(c: &mut Canvas, at: (f32, f32), k: f32, i: Ink) {
    c.fill(b(at.0 - 6.0 * k, at.1 + 2.0 * k, 6.0 * k, 5.0 * k), 2.5 * k, i);
    c.line(&[(at.0 - 0.8 * k, at.1 + 4.0 * k), (at.0 - 0.8 * k, at.1 - 6.0 * k), (at.0 + 5.0 * k, at.1 - 3.5 * k)], 1.7 * k, i);
}
fn speaker(c: &mut Canvas, at: (f32, f32), v: f32, mute: bool) {
    let (x, y) = (at.0 - 4.0, at.1);
    c.shape(&[(x - 5.0, y - 2.6), (x - 2.0, y - 2.6), (x + 2.0, y - 6.0), (x + 2.0, y + 6.0), (x - 2.0, y + 2.6), (x - 5.0, y + 2.6)], TEXT);
    if mute {
        c.line(&[(x + 5.0, y - 3.0), (x + 11.0, y + 3.0)], 1.6, WARN);
        c.line(&[(x + 5.0, y + 3.0), (x + 11.0, y - 3.0)], 1.6, WARN);
        return;
    }
    for (i, r) in [4.5, 8.0].into_iter().enumerate() {
        let pts: Vec<_> = (-4..=4).map(|k| {
            let a = k as f32 * 0.21;
            (x + 1.5 + a.cos() * r, y + a.sin() * r)
        }).collect();
        c.line(&pts, 1.6, TEXT.a(if v > i as f32 * 0.45 + 0.005 { 1.0 } else { 0.3 }));
    }
}
