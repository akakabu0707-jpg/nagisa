//! 見た目と動き。Windowsのことは何も知らないので、単体で絵にして確かめられる。
use crate::cal;
use crate::paint::{b, Art, Box4, Canvas, Ink, Type};
use std::rc::Rc;
use tiny_skia::Pixmap;

/// 窓の高さ。ほとんどは透明で、クリックは下の窓へ通り抜ける。
pub const TALL: f32 = 300.0;
/// 大きいカードを開いている間だけの高さ
pub const TALLER: f32 = 720.0;
/// Windows 11のタスクバーと同じ高さ
pub const BAR: f32 = 48.0;
const ISLE: f32 = 40.0;
/// 再生中の島の幅
const WIDE: f32 = 190.0;
const ICON: f32 = 28.0;
const REACH: f32 = 84.0;

const BASE: Ink = Ink(0x0d, 0x18, 0x1e, 0.9);
const TEXT: Ink = Ink(0xf0, 0xf5, 0xf6, 1.0);
const SOFT: Ink = Ink(0xbc, 0xcd, 0xd4, 1.0);
const MAIN: Ink = Ink(0x4c, 0xc9, 0xd9, 1.0);
/// 新着の印
const NEWS: Ink = Ink(0xe8, 0x4d, 0x4f, 1.0);
const WARN: Ink = Ink(0xff, 0xc8, 0x57, 1.0);
const WHITE: Ink = Ink(255, 255, 255, 1.0);

#[derive(Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<Rc<Art>>,
    pub open: usize,
    pub active: bool,
    /// 新着。数が分からないときは Some(0)
    pub news: Option<u32>,
}
#[derive(Clone)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub art: Option<Rc<Art>>,
    pub tint: Ink,
    pub playing: bool,
    /// 止まってしばらくたっているので、絵だけにする
    pub rest: bool,
    /// 今の位置と長さ。長さが0なら分からない
    pub at: f32,
    pub len: f32,
}
/// 音の出口（スピーカーやイヤホン）1つ
#[derive(Clone)]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    /// 今使っている出口
    pub main: bool,
    pub voices: Vec<Voice>,
}
/// その出口から音を出しているアプリ
#[derive(Clone)]
pub struct Voice {
    pub key: String,
    pub name: String,
    pub icon: Option<Rc<Art>>,
    pub volume: f32,
    pub mute: bool,
    /// 今その出口で鳴らせる状態か。false なら、次に鳴ったときのための設定
    pub live: bool,
}
/// 入っているアプリ
#[derive(Clone)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub icon: Option<Rc<Art>>,
}
#[derive(Clone, PartialEq)]
pub enum Card {
    Media,
    Mixer,
    Calendar,
    Start,
    /// アプリの窓のプレビュー
    Windows(String),
    /// 残り秒数
    Confirm(u32),
    Notice(String, String),
    /// 裏で動いているアプリ
    Tray,
}
/// 裏で動いているアプリ1つ
#[derive(Clone)]
pub struct Behind {
    pub it: Item,
    pub tip: String,
}
pub struct Model {
    pub tray: Vec<Behind>,
    /// まだ調べている途中か
    pub tray_wait: bool,
    pub apps: Vec<App>,
    pub media: Option<Media>,
    pub cpu: f32,
    pub mem: f32,
    pub gpu: Option<f32>,
    pub sounds: Vec<Sound>,
    pub items: Vec<Item>,
    pub pins: Vec<Item>,
    pub query: String,
    /// 探して見つかったもの。items の番号
    pub found: Vec<usize>,
    /// 見つかったファイルとフォルダー
    pub files: Vec<File>,
    /// すいすいが入っているか
    pub suisui: bool,
    /// 矢印キーで選んでいる行
    pub pick: usize,
    pub today: (i32, i32, i32),
    pub volume: Option<(f32, bool)>,
    pub date: String,
    pub time: String,
    /// タスクバーを置き換えているか、横に並べて試しているだけか
    pub replaced: bool,
    /// 元のタスクバーを一時的に出しているか
    pub peeking: bool,
    pub card: Option<Card>,
    /// プレビューに出す窓
    pub views: Vec<View>,
}
/// 見つかったファイル
#[derive(Clone)]
pub struct File {
    /// id は場所そのもの
    pub it: Item,
    pub place: String,
    pub dir: bool,
}
impl Model {
    /// 検索の行の数。アプリ、ファイル、最後にウェブと「すべて探す」
    pub fn rows(&self) -> usize {
        self.found.len() + self.files.len() + 2
    }
    pub fn row(&self, i: usize) -> Hit {
        let n = self.found.len();
        if let Some(it) = self.found.get(i).and_then(|k| self.items.get(*k)) {
            Hit::Item(it.id.clone())
        } else if let Some(f) = i.checked_sub(n).and_then(|i| self.files.get(i)) {
            Hit::File(f.it.id.clone(), f.dir)
        } else if i + 1 == self.rows() {
            Hit::Files
        } else {
            Hit::Web
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct View {
    pub hwnd: isize,
    pub title: String,
    /// いま使っている窓
    pub front: bool,
    /// 最小化されている
    pub small: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    /// プレビューの窓を選ぶ、閉じる
    Window(isize),
    Shut(isize),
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
    Search,
    /// 起動するアプリ
    Item(String),
    /// 見つかったファイル（フォルダーか）と、そのある場所
    File(String, bool),
    Place(String),
    Web,
    Files,
    Power,
    Native,
    Settings,
    /// この出口に切り替える
    Use(String),
    /// 音量のつまみ。出口と、アプリ
    Slide(String, Option<String>),
    Mute(String, Option<String>),
    /// 出口の並べ替えの持ち手
    Grip(String),
    Month(i32),
    Notices,
    SoundSettings,
    /// 裏のアプリを開く、そのアプリのメニューを出す
    Tray(String),
    TrayMenu(String),
    TrayOpen,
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
    /// 新着の印の大きさと、消えていく間も見せる数
    badge: Spring,
    /// 下のバーの、出ている度合いと、使っている度合い
    open: Spring,
    lit: Spring,
    mark: String,
    here: bool,
    /// 並べ替えたときに、前の場所からすべって動く
    slide: Spring,
    was: f32,
    moved: bool,
}

pub struct Ui {
    slots: Vec<Slot>,
    mag: Spring,
    /// 最後にDockの上にあったときの、マウスの横位置
    last: f32,
    dock: (f32, f32),
    media_w: Spring,
    show_media: Option<Media>,
    card: Option<Card>,
    card_t: Spring,
    pub hits: Vec<(Box4, Hit)>,
    pub lively: bool,
    tall: f32,
    /// 持ち上げている出口と、マウスの高さ
    pub lift: Option<(String, f32)>,
    /// つかんでいるアイコンと、その真ん中の横位置
    pub carry: Option<(String, f32)>,
    /// 出口ごとの、一覧の中での高さ。入れ替わるとすべって動く
    rows: Vec<(String, Spring)>,
    /// 出口の箱の、今の場所（上端、下端）
    pub boxes: Vec<(String, f32, f32)>,
    dt: f32,
    slid: bool,
    /// 長い一覧の送り
    pub roll: Spring,
    roll_most: f32,
    room: f32,
    /// 今月から何か月ずらしているか
    pub month: i32,
    /// 絵がまだないので、取ってきてほしいアプリ
    pub need: Vec<String>,
    /// 窓を映す場所（ピクセル）
    pub views: Vec<(isize, Box4)>,
    /// 開いているプレビューのカード
    pub sill: Option<Box4>,
    /// 検索の文字を打つ場所
    pub field: Option<Box4>,
}

fn zoom(u: f32, amount: f32) -> f32 {
    let c = (u.abs() / REACH).min(1.0) * std::f32::consts::FRAC_PI_2;
    1.0 + amount * c.cos().powi(2)
}

fn isle(c: &mut Canvas, r: Box4, ink: Ink) {
    for (d, a) in [(6.0, 0.03), (3.5, 0.05), (1.5, 0.09)] {
        c.fill(b(r.x, r.y + 1.0, r.w, r.h).grow(d), r.h / 2.0 + d, Ink(0, 0, 0, a));
    }
    if c.glass(r, r.h / 2.0, ink, false) {
        return;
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
        Ui { slots: vec![], mag: Spring::default(), last: 0.0, dock: (0.0, 0.0), media_w: Spring::default(), show_media: None, card: None, card_t: Spring::default(), hits: vec![], lively: true, tall: TALL, lift: None, carry: None, rows: vec![], boxes: vec![], dt: 0.0, slid: false, roll: Spring::default(), roll_most: 0.0, room: 100.0, month: 0, need: vec![], field: None, views: vec![], sill: None }
    }
    /// アイコン1つ分の幅と、いちばん左のアイコン（スタートの次）の左端
    fn spots(&self, wide: f32) -> (f32, f32) {
        let count = 1.0 + self.slots.iter().map(|s| s.grow.x).sum::<f32>();
        let step = ((wide - 1120.0) / count).clamp(30.0, 44.0);
        (step, wide / 2.0 - count * step / 2.0 + step)
    }
    /// つかんでいるアイコンの場所から、何番目に入るかを決める
    pub fn place_of(&self, x: f32, wide: f32) -> usize {
        let (step, left) = self.spots(wide);
        (((x - left) / step).floor().max(0.0) as usize).min(self.slots.len().saturating_sub(1))
    }
    /// アイコンの今の真ん中
    pub fn middle(&self, id: &str) -> Option<f32> {
        self.hits.iter().find(|(_, h)| matches!(h, Hit::App(i) if i == id)).map(|(r, _)| r.mid().0)
    }
    /// 並べ替えた。次に描くとき、前の場所からすべらせる
    pub fn shuffled(&mut self) {
        self.slots.iter_mut().for_each(|s| s.moved = true);
    }
    pub fn sync(&mut self, apps: &[App]) {
        let first = self.slots.is_empty();
        let mut old: Vec<Option<Slot>> = std::mem::take(&mut self.slots).into_iter().map(Some).collect();
        for a in apps {
            let was = old.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.app.id == a.id)).and_then(Option::take);
            let mut s = was.unwrap_or(Slot { app: a.clone(), grow: Spring::at(if first { 1.0 } else { 0.0 }), hop: None, badge: Spring::default(), open: Spring::at((a.open > 0) as u8 as f32), lit: Spring::at(a.active as u8 as f32), mark: String::new(), here: true, slide: Spring::default(), was: 0.0, moved: false });
            if a.open > 0 && s.app.open == 0 {
                s.hop = None;
            }
            if let Some(n) = a.news {
                // 届いたときに1回だけ跳ねる。数が減っただけなら跳ねない
                if self.lively && !first && s.app.news.is_none_or(|o| n > o) {
                    s.hop = Some(0.0);
                }
                s.mark = crate::news::mark(n);
            }
            s.open.to = (a.open > 0) as u8 as f32;
            s.lit.to = a.active as u8 as f32;
            s.badge.to = a.news.is_some() as u8 as f32;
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
    /// つまみの溝の場所
    pub fn track(&self, h: &Hit) -> Option<Box4> {
        self.hits.iter().rev().find(|(_, x)| x == h).map(|(r, _)| r.grow(-SLACK))
    }
    pub fn scroll(&mut self, by: f32) {
        self.roll.to = (self.roll.to + by).clamp(0.0, self.roll_most);
    }
    /// 一覧の中の行が見えるところまで送る
    pub fn show_row(&mut self, i: usize) {
        let top = i as f32 * ROW;
        self.roll.to = self.roll.to.min(top).max(top + ROW - self.room).max(0.0);
    }
    /// カードがまだ見えているか（閉じる途中も）
    pub fn carded(&self) -> bool {
        self.card.is_some()
    }

    /// 1こま描く。まだ動いているものがあれば true。
    pub fn frame(&mut self, m: &Model, mouse: Option<(f32, f32)>, dt: f32, map: &mut Pixmap, text: &mut Type, scale: f32) -> bool {
        let dt = if self.lively { dt.min(0.034) } else { 10.0 };
        map.fill(tiny_skia::Color::TRANSPARENT);
        self.hits.clear();
        self.need.clear();
        self.views.clear();
        self.sill = None;
        text.clear.clear();
        self.field = None;
        self.boxes.clear();
        (self.dt, self.slid) = (dt, false);
        self.tall = map.height() as f32 / scale;
        let tall = self.tall;
        let wide = map.width() as f32 / scale;
        let cy = tall - BAR / 2.0;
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
        let step = ((wide - 1120.0) / count).clamp(30.0, 44.0);
        let icon = ICON.min(step - 6.0);
        let total = count * step;
        let left = wide / 2.0 - total / 2.0;
        let over = mouse.filter(|p| p.1 > tall - BAR - 8.0 && p.0 > self.dock.0 && p.0 < self.dock.1);
        if let Some(p) = over {
            self.last = p.0;
        }
        self.mag.to = over.is_some() as u8 as f32;
        busy |= self.mag.step(dt, 20.0, 0.004);
        // その場で大きくなるだけで、場所も幅も変えない。となりのものは動かない
        let amount = if self.lively { (step - 3.0) / icon - 1.0 } else { 0.0 } * self.mag.x;
        let last = self.last;
        self.dock = (left - 7.0, left + total + 7.0);
        let dock = b(self.dock.0, cy - ISLE / 2.0, self.dock.1 - self.dock.0, ISLE);
        isle(&mut c, dock, BASE);
        self.hits.push((dock, Hit::Bar));
        let mut at = left + step;
        for s in &mut self.slots {
            let held = self.carry.as_ref().filter(|c| c.0 == s.app.id).map(|c| (c.1 - step / 2.0).clamp(left + step * 0.6, left + total - step));
            if std::mem::take(&mut s.moved) {
                s.slide.x = s.was - at;
            }
            if let Some(x) = held {
                // つかんでいる間は、カーソルに付いてくる
                s.slide = Spring { x: x - at, v: 0.0, to: 0.0 };
                busy = true;
            } else {
                busy |= s.slide.step(dt, 22.0, 0.2);
            }
            if !self.lively {
                s.badge.x = s.badge.to;
                s.open.x = s.open.to;
                s.lit.x = s.lit.to;
            }
            busy |= s.open.step(dt, 16.0, 0.004) | s.lit.step(dt, 15.0, 0.004);
            busy |= s.badge.step(dt, 18.0, 0.01);
            s.was = at + s.slide.x;
            at += step * s.grow.x.clamp(0.0, 1.0);
        }
        let held = self.carry.as_ref().and_then(|c| self.slots.iter().position(|s| s.app.id == c.0)).map(|i| i + 1);
        let mut starts = vec![left];
        for i in 0..=self.slots.len() {
            let grow = if i == 0 { 1.0 } else { self.slots[i - 1].grow.x.clamp(0.0, 1.0) };
            starts.push(starts[i] + step * grow);
        }
        let mut label = None;
        // つかんでいるものは、最後に描いて一番手前に
        for i in (0..=self.slots.len()).filter(|i| Some(*i) != held).chain(held) {
            let grow = if i == 0 { 1.0 } else { self.slots[i - 1].grow.x.clamp(0.0, 1.0) };
            let (from, to) = (starts[i], starts[i + 1]);
            let slide = if i == 0 { 0.0 } else { self.slots[i - 1].slide.x };
            let mid = (from + to) / 2.0 + slide;
            let k = if held.is_none() { zoom((from + to) / 2.0 - last, amount) } else if held == Some(i) { (step - 3.0) / icon } else { 1.0 };
            let size = icon * k * grow;
            let foot = cy + icon / 2.0 - 2.0;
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
            let up = if held == Some(i) { 5.0 } else { 0.0 } + s.hop.map_or(0.0, |t| (t * std::f32::consts::PI / 0.55).sin().abs() * 15.0 * (1.0 - t / 3.6));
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
            if s.open.x > 0.02 {
                // 使うアプリが変わると、色と長さがなめらかに移る
                let (o, l) = (s.open.x.clamp(0.0, 1.0), s.lit.x.clamp(0.0, 1.0));
                let w = (5.0 + 9.0 * l) * o;
                let ink = SOFT.a(0.8).mix(MAIN, l);
                c.fill(b(mid - w / 2.0, cy + 16.0 - 1.5 * o, w, 3.0 * o), 1.5 * o, ink.a(ink.3 * o));
            }
            // 新着の印。アイコンの右上に重ねるだけで、となりは動かさない
            if s.badge.x > 0.02 {
                let g = s.badge.x.min(1.15);
                let tw = if s.mark.is_empty() { 0.0 } else { c.text.width(&s.mark, 10.5 * scale, true) / scale };
                let h = if s.mark.is_empty() { 11.0 } else { 16.0 };
                let w = if s.mark.is_empty() { h } else { (tw + 9.0).max(h) };
                let (x, y) = (r.x + r.w - 3.0, r.y + 4.0);
                let e = b(x - w * g / 2.0, y - h * g / 2.0, w * g, h * g);
                c.fill(e.grow(1.8), h * g / 2.0 + 1.8, BASE);
                c.fill(e, h * g / 2.0, NEWS);
                if g > 0.7 {
                    c.write(&s.mark, x - tw / 2.0, y, 10.5, true, WHITE);
                }
            }
            c.alpha = 1.0;
            if s.here {
                self.hits.push((zone, Hit::App(s.app.id.clone())));
                if on && held.is_none() {
                    label = Some((mid, foot - size, s.app.name.clone()));
                }
            }
        }

        // 検索
        let sw = if wide >= 1500.0 { 168.0 } else { ISLE };
        let r = b(dock.x - 10.0 - sw, cy - ISLE / 2.0, sw, ISLE);
        let on = mouse.is_some_and(|p| r.has(p));
        isle(&mut c, r, BASE.mix(WHITE, if on { 0.08 } else { 0.0 }));
        glass(&mut c, (r.x + 20.0, cy), SOFT.mix(TEXT, on as u8 as f32));
        if sw > 60.0 {
            c.write("検索", r.x + 38.0, cy, 12.5, false, SOFT);
        }
        self.hits.push((r, Hit::Search));
        let edge = r.x;

        // 再生中
        if let Some(n) = &m.media {
            self.show_media = Some(n.clone());
        }
        let room = (edge - 24.0).min(320.0);
        if let Some(n) = &self.show_media {
            let near = mouse.is_some_and(|p| p.1 > tall - BAR && p.0 > edge - 12.0 - self.media_w.x.max(40.0) && p.0 < edge - 6.0);
            let tw = c.text.width(&n.title, 13.0 * scale, true) / scale;
            let aw = c.text.width(&n.artist, 11.0 * scale, false) / scale;
            self.media_w.to = if m.media.is_none() {
                0.0
            } else if near {
                (tw.max(aw) + 66.0).clamp(WIDE, 320.0).min(room)
            } else if n.rest {
                ISLE
            } else {
                // 曲名の長さでは変えない。曲が変わっても、止めても、幅はそのまま
                WIDE.min(room)
            };
            busy |= self.media_w.step(dt, 15.0, 0.2);
            let w = self.media_w.x;
            if w > 8.0 {
                let r = b(edge - 10.0 - w, cy - ISLE / 2.0, w, ISLE);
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
                    let two = (((w - 200.0) / 50.0).clamp(0.0, 1.0)).max(if tw + 66.0 < 200.0 && near { 1.0 } else { 0.0 });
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
        let gauges: Vec<(f32, &str)> = [Some((m.cpu, "CPU")), m.gpu.map(|g| (g, "GPU")), Some((m.mem, "メモリ"))].into_iter().flatten().collect();
        let r = b(x, cy - ISLE / 2.0, 14.0 + gauges.len() as f32 * 63.0, ISLE);
        isle(&mut c, r, BASE);
        hot(r, &mut c);
        for (i, (v, name)) in gauges.into_iter().enumerate() {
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
        let (vol_x, clock_x) = (r.x + vw / 2.0, z.x + z.w / 2.0);
        x += r.w + 8.0;

        let mut tray_x = x;
        if m.replaced {
            let r = b(x, cy - ISLE / 2.0, ISLE, ISLE);
            isle(&mut c, r, if m.peeking { MAIN.mix(BASE, 0.35) } else { BASE });
            hot(r, &mut c);
            let d = if m.peeking { -1.0 } else { 1.0 };
            let (mx, my) = r.mid();
            c.line(&[(mx - 5.0, my + 2.5 * d), (mx, my - 2.5 * d), (mx + 5.0, my + 2.5 * d)], 1.9, TEXT);
            tray_x = mx;
            self.hits.push((r, if m.peeking { Hit::Peek } else { Hit::TrayOpen }));
            if mouse.is_some_and(|p| r.has(p)) {
                label = Some((mx, cy - 16.0, if m.peeking { "タスクバーをしまう" } else { "裏で動いているアプリ" }.into()));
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
            c.alpha = if self.lively && mid > dock.x && mid < dock.x + dock.w { self.mag.x.clamp(0.0, 1.0) } else { 1.0 };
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
            if self.card.is_none() || self.card_t.x == 0.0 {
                self.roll = Spring::default();
                self.month = 0;
            }
            self.card = Some(k.clone());
        }
        self.roll.to = self.roll.to.clamp(0.0, self.roll_most.max(0.0));
        busy |= self.roll.step(dt, 24.0, 0.2);
        busy |= self.card_t.step(dt, 20.0, 0.004);
        let t = self.card_t.x.clamp(0.0, 1.0);
        if t < 0.01 && m.card.is_none() {
            self.card = None;
        }
        if let Some(k) = self.card.clone() {
            let low = tall - BAR - 10.0 + (1.0 - t) * 16.0;
            c.alpha = t;
            match k {
                Card::Media => {
                    if let Some(n) = self.show_media.clone() {
                        let w = 372.0;
                        let mid = edge - 10.0 - self.media_w.x / 2.0;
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
                Card::Mixer => self.mixer(&mut c, m, mouse, (vol_x, low), wide),
                Card::Calendar => self.calendar(&mut c, m, mouse, (clock_x, low), wide),
                Card::Tray => self.tray(&mut c, m, mouse, (tray_x, low), wide),
                Card::Start => self.start(&mut c, m, mouse, (dock.x + dock.w / 2.0, low), wide),
                Card::Windows(id) => self.windows(&mut c, m, &id, mouse, (low, wide, t)),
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
        busy | self.slid
    }

    /// 窓のプレビュー。映像そのものは、上に重ねた窓にWindowsが映す
    fn windows(&mut self, c: &mut Canvas, m: &Model, id: &str, mouse: Option<(f32, f32)>, (low, wide, t): (f32, f32, f32)) {
        let Some(mid) = self.hits.iter().find(|(_, h)| matches!(h, Hit::App(i) if i == id)).map(|(r, _)| r.mid().0) else { return };
        let icon = self.slots.iter().find(|s| s.app.id == id).and_then(|s| s.app.icon.clone());
        let (pad, gap, head) = (10.0, 8.0, 32.0);
        let most = ((wide - 40.0) / 128.0).floor().max(1.0) as usize;
        let n = m.views.len().min(most);
        if n == 0 {
            return;
        }
        let w = ((wide - 40.0 - pad * 2.0 - gap * (n as f32 - 1.0)) / n as f32).min(216.0);
        let h = (w * 0.5625).round();
        let all = pad * 2.0 + w * n as f32 + gap * (n as f32 - 1.0);
        let r = b((mid - all / 2.0).clamp(10.0, (wide - all - 10.0).max(10.0)), low - h - head - pad - 4.0, all, h + head + pad + 4.0);
        plate(c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
        self.hits.push((r, Hit::Bar));
        self.sill = Some(r);
        for (i, v) in m.views.iter().take(n).enumerate() {
            let x = r.x + pad + i as f32 * (w + gap);
            let tile = b(x - 4.0, r.y + 4.0, w + 8.0, r.h - 8.0);
            let on = mouse.is_some_and(|p| tile.has(p));
            if on || v.front {
                c.fill(tile, 14.0, WHITE.a(if on { 0.14 } else { 0.06 }));
            }
            self.hits.push((tile, Hit::Window(v.hwnd)));
            let y = r.y + 4.0 + head / 2.0;
            if let Some(a) = &icon {
                c.art(a, b(x + 4.0, y - 8.0, 16.0, 16.0), 0.0);
            }
            let s = c.text.fit(&v.title, 12.0 * c.s, v.front, (w - 56.0) * c.s);
            c.write(&s, x + 26.0, y, 12.0, v.front, if on || v.front { TEXT } else { SOFT });
            // 閉じる
            let z = b(x + w - 24.0, y - 11.0, 22.0, 22.0);
            let hot = mouse.is_some_and(|p| z.has(p));
            if on {
                if hot {
                    c.fill(z, 7.0, Ink(0xe0, 0x4a, 0x4a, 0.95));
                }
                let (mx, my) = z.mid();
                let ink = if hot { WHITE } else { SOFT };
                c.line(&[(mx - 4.0, my - 4.0), (mx + 4.0, my + 4.0)], 1.6, ink);
                c.line(&[(mx - 4.0, my + 4.0), (mx + 4.0, my - 4.0)], 1.6, ink);
            }
            self.hits.push((z, Hit::Shut(v.hwnd)));
            let q = b(x, r.y + 4.0 + head, w, h);
            c.fill(q, 8.0, Ink(0, 0, 0, 0.28));
            if v.small || cfg!(not(windows)) {
                // しまってある窓は映せないことが多いので、アイコンで示す
                if let Some(a) = &icon {
                    c.art(a, b(q.mid().0 - 18.0, q.mid().1 - 26.0, 36.0, 36.0), 0.0);
                }
                let s = "最小化中";
                let sw = c.text.width(s, 11.0 * c.s, false) / c.s;
                c.write(s, q.mid().0 - sw / 2.0, q.mid().1 + 26.0, 11.0, false, SOFT);
            } else if t > 0.75 && m.card.is_some() {
                let k = c.s;
                self.views.push((v.hwnd, b(q.x * k, q.y * k, q.w * k, q.h * k)));
            }
            if v.front {
                c.fill(b(q.mid().0 - 9.0, r.y + r.h - 6.5, 18.0, 3.0), 1.5, MAIN);
            }
        }
    }

    fn mixer(&mut self, c: &mut Canvas, m: &Model, mouse: Option<(f32, f32)>, at: (f32, f32), wide: f32) {
        let w = 420.0;
        let high = |s: &Sound| 78.0 + s.voices.len() as f32 * 38.0;
        let all: f32 = m.sounds.iter().map(|s| high(s) + 10.0).sum::<f32>() - 10.0;
        let room = all.clamp(60.0, self.tall - BAR - 100.0);
        self.roll_most = (all - room).max(0.0);
        let r = b((at.0 - w / 2.0).clamp(10.0, wide - w - 10.0), at.1 - room - 66.0, w, room + 66.0);
        plate(c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
        self.hits.push((r, Hit::Bar));
        c.write("音量", r.x + 20.0, r.y + 26.0, 15.0, true, TEXT);
        if m.sounds.iter().any(|s| s.voices.iter().any(|v| !v.live)) {
            c.write("薄いアプリは、次に鳴ったとき反映されます", r.x + 60.0, r.y + 27.0, 11.0, false, SOFT);
        }
        let z = b(r.x + w - 132.0, r.y + 11.0, 118.0, 30.0);
        button(c, z, "サウンドの設定", mouse, false);
        self.hits.push((z, Hit::SoundSettings));
        if m.sounds.is_empty() {
            c.write("音の出口が見つかりません", r.x + 20.0, r.y + 76.0, 13.0, false, SOFT);
            return;
        }
        let (top, end) = (r.y + 50.0, r.y + 50.0 + room);
        let whole = c.alpha;
        self.rows.retain(|(id, _)| m.sounds.iter().any(|s| s.id == *id));
        let mut at = 0.0;
        // 持ち上げているものは、最後に描いて一番手前に
        let mut order: Vec<(&Sound, f32)> = vec![];
        for s in &m.sounds {
            let i = self.rows.iter().position(|(id, _)| *id == s.id).unwrap_or_else(|| {
                self.rows.push((s.id.clone(), Spring::at(at)));
                self.rows.len() - 1
            });
            let r = &mut self.rows[i].1;
            r.to = at;
            self.slid |= r.step(self.dt, 26.0, 0.2);
            order.push((s, r.x));
            at += high(s) + 10.0;
        }
        let held = self.lift.clone();
        if let Some((id, my)) = &held {
            if let Some(o) = order.iter_mut().find(|(s, _)| s.id == *id) {
                o.1 = my - top + self.roll.x - 20.0;
            }
            order.sort_by_key(|(s, _)| s.id == *id);
        }
        for (s, row) in order {
            let h = high(s);
            let up = held.as_ref().is_some_and(|(id, _)| *id == s.id);
            let y = top - self.roll.x + row;
            self.boxes.push((s.id.clone(), y, y + h));
            // 枠からはみ出す行は、だんだん薄くする
            let seen = |y: f32, h: f32| (((y + h).min(end) - y.max(top)) / h).clamp(0.0, 1.0).powi(2);
            let bx = b(r.x + 10.0, y.max(top), w - 20.0, (y + h).min(end) - y.max(top));
            if bx.h > 4.0 {
                c.alpha = whole;
                if up {
                    c.fill(bx.grow(2.0), 15.0, Ink(0x1d, 0x30, 0x39, 1.0));
                    c.edge(bx.grow(2.0), 15.0, 1.4, MAIN);
                } else {
                    c.fill(bx, 14.0, if s.main { MAIN.a(0.13) } else { WHITE.a(0.05) });
                }
                let a = seen(y, 38.0);
                if a > 0.02 {
                    c.alpha = whole * a;
                    let grip = b(bx.x + 2.0, y + 4.0, 24.0, 32.0);
                    let near = up || mouse.is_some_and(|p| grip.has(p));
                    for k in 0..6 {
                        let (gx, gy) = (bx.x + 11.0 + (k % 2) as f32 * 5.0, y + 14.5 + (k / 2) as f32 * 5.5);
                        c.fill(b(gx - 1.3, gy - 1.3, 2.6, 2.6), 1.3, if near { TEXT } else { SOFT.a(0.6) });
                    }
                    let dot = (bx.x + 36.0, y + 20.0);
                    c.ring(dot, 6.0, 1.8, 1.0, if s.main { MAIN } else { SOFT });
                    if s.main {
                        c.fill(b(dot.0 - 3.0, dot.1 - 3.0, 6.0, 6.0), 3.0, MAIN);
                    }
                    let tag = if s.main { "使用中" } else { "これを使う" };
                    let tw = c.text.width(tag, 12.0 * c.s, true) / c.s;
                    let head = b(bx.x, y, bx.w, 38.0);
                    let on = mouse.is_some_and(|p| head.has(p)) && !s.main;
                    let name = c.text.fit(&s.name, 13.5 * c.s, true, (bx.w - tw - 80.0) * c.s);
                    c.write(&name, bx.x + 51.0, y + 20.0, 13.5, true, TEXT);
                    if on {
                        c.fill(b(bx.x + bx.w - tw - 26.0, y + 8.0, tw + 18.0, 24.0), 8.0, MAIN);
                    }
                    c.write(tag, bx.x + bx.w - tw - 17.0, y + 20.0, 12.0, true, if on { Ink(0x06, 0x22, 0x2a, 1.0) } else if s.main { MAIN } else { SOFT });
                    if a > 0.5 && !s.main {
                        self.hits.push((head, Hit::Use(s.id.clone())));
                    }
                    if a > 0.5 {
                        self.hits.push((grip, Hit::Grip(s.id.clone())));
                    }
                }
                let a = seen(y + 38.0, 34.0);
                if a > 0.02 {
                    c.alpha = whole * a;
                    let cy = y + 53.0;
                    let mu = b(bx.x + 8.0, cy - 15.0, 30.0, 30.0);
                    if mouse.is_some_and(|p| mu.has(p)) {
                        c.fill(mu, 9.0, WHITE.a(0.12));
                    }
                    speaker(c, (mu.mid().0 - 2.0, cy), s.volume, s.mute);
                    let h = Hit::Slide(s.id.clone(), None);
                    let t = b(bx.x + 48.0, cy - 3.0, bx.w - 104.0, 6.0);
                    slider(c, t, s.volume, s.mute, mouse, if s.main { MAIN } else { SOFT });
                    number(c, bx.x + bx.w - 14.0, cy, s.volume);
                    if a > 0.5 {
                        self.hits.push((mu, Hit::Mute(s.id.clone(), None)));
                        self.hits.push((t.grow(SLACK), h));
                    }
                }
                for (i, v) in s.voices.iter().enumerate() {
                    let yy = y + 72.0 + i as f32 * 38.0;
                    let a = seen(yy, 38.0);
                    if a < 0.02 {
                        continue;
                    }
                    c.alpha = whole * a * if v.live { 1.0 } else { 0.5 };
                    let cy = yy + 19.0;
                    let mu = b(bx.x + 11.0, cy - 13.0, 26.0, 26.0);
                    match &v.icon {
                        Some(i) => c.art(i, mu.grow(-2.0), 0.0),
                        None => speaker(c, (mu.mid().0 - 2.0, cy), v.volume, v.mute),
                    }
                    if v.mute {
                        c.fill(mu.grow(1.0), 7.0, Ink(0x0d, 0x18, 0x1e, 0.6));
                        c.line(&[(mu.x + 4.0, mu.y + 4.0), (mu.x + 22.0, mu.y + 22.0)], 2.4, WARN);
                    } else if mouse.is_some_and(|p| mu.has(p)) {
                        c.edge(mu.grow(1.0), 7.0, 1.5, WHITE.a(0.4));
                    }
                    let n = c.text.fit(&v.name, 12.5 * c.s, false, 116.0 * c.s);
                    c.write(&n, bx.x + 48.0, cy, 12.5, false, TEXT.a(0.9));
                    let t = b(bx.x + 176.0, cy - 2.5, bx.w - 232.0, 5.0);
                    slider(c, t, v.volume, v.mute, mouse, WHITE.a(0.85));
                    number(c, bx.x + bx.w - 14.0, cy, v.volume);
                    if a > 0.5 {
                        self.hits.push((mu, Hit::Mute(s.id.clone(), Some(v.key.clone()))));
                        self.hits.push((t.grow(SLACK), Hit::Slide(s.id.clone(), Some(v.key.clone()))));
                    }
                }
            }
        }
        c.alpha = whole;
    }

    fn calendar(&mut self, c: &mut Canvas, m: &Model, mouse: Option<(f32, f32)>, at: (f32, f32), wide: f32) {
        let (y, mo) = cal::shift(m.today.0, m.today.1, self.month);
        let lead = cal::weekday(y, mo, 1);
        let rows = (lead + cal::days(y, mo) + 6) / 7;
        let (w, cell) = (336.0, 44.0);
        let mut names: Vec<(i32, &str)> = (1..=cal::days(y, mo)).filter_map(|d| cal::holiday(y, mo, d).map(|n| (d, n))).collect();
        names.truncate(5);
        let h = 128.0 + rows as f32 * 38.0 + 52.0 + if names.is_empty() { 0.0 } else { 12.0 + names.len().div_ceil(2) as f32 * 20.0 };
        let r = b((at.0 - w / 2.0).clamp(10.0, wide - w - 10.0), at.1 - h, w, h);
        plate(c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
        self.hits.push((r, Hit::Bar));
        let week = ["日", "月", "火", "水", "木", "金", "土"];
        c.write(&m.time, r.x + 20.0, r.y + 32.0, 28.0, true, TEXT);
        let t = format!("{}月{}日 {}曜日", m.today.1, m.today.2, week[cal::weekday(m.today.0, m.today.1, m.today.2) as usize]);
        let tw = c.text.width(&t, 13.0 * c.s, false) / c.s;
        c.write(&t, r.x + w - 20.0 - tw, r.y + 34.0, 13.0, false, SOFT);
        c.fill(b(r.x + 16.0, r.y + 58.0, w - 32.0, 1.0), 0.0, WHITE.a(0.1));
        c.write(&format!("{y}年 {mo}月"), r.x + 20.0, r.y + 82.0, 15.0, true, TEXT);
        for (i, by) in [-1, 1].into_iter().enumerate() {
            let z = b(r.x + w - 82.0 + i as f32 * 34.0, r.y + 67.0, 30.0, 30.0);
            if mouse.is_some_and(|p| z.has(p)) {
                c.fill(z, 9.0, WHITE.a(0.12));
            }
            let (x, yy, d) = (z.mid().0, z.mid().1, by as f32);
            c.line(&[(x - 2.5 * d, yy - 5.0), (x + 2.5 * d, yy), (x - 2.5 * d, yy + 5.0)], 1.8, TEXT);
            self.hits.push((z, Hit::Month(by)));
        }
        if self.month != 0 {
            let z = b(r.x + w - 150.0, r.y + 68.0, 60.0, 28.0);
            button(c, z, "今月", mouse, false);
            self.hits.push((z, Hit::Month(0)));
        }
        let mid = |i: i32| r.x + 14.0 + cell * (i as f32 + 0.5);
        let put = |c: &mut Canvas, s: &str, x: f32, y: f32, size: f32, bold: bool, ink: Ink| {
            let w = c.text.width(s, size * c.s, bold) / c.s;
            c.write(s, x - w / 2.0, y, size, bold, ink);
        };
        const RED: Ink = Ink(0xff, 0x8a, 0x80, 1.0);
        const BLUE: Ink = Ink(0x8a, 0xb8, 0xff, 1.0);
        for i in 0..7 {
            put(c, week[i as usize], mid(i), r.y + 114.0, 11.5, false, [RED, SOFT, SOFT, SOFT, SOFT, SOFT, BLUE][i as usize]);
        }
        for d in 1..=cal::days(y, mo) {
            let n = lead + d - 1;
            let (i, row) = (n % 7, n / 7);
            let (x, yy) = (mid(i), r.y + 146.0 + row as f32 * 38.0);
            let hol = cal::holiday(y, mo, d).is_some();
            let ink = if i == 0 || hol { RED } else if i == 6 { BLUE } else { TEXT };
            if (y, mo, d) == m.today {
                c.fill(b(x - 16.0, yy - 16.0, 32.0, 32.0), 16.0, MAIN);
                put(c, &d.to_string(), x, yy, 14.0, true, Ink(0x06, 0x22, 0x2a, 1.0));
            } else {
                put(c, &d.to_string(), x, yy, 14.0, false, ink);
            }
        }
        let mut yy = r.y + 128.0 + rows as f32 * 38.0;
        if !names.is_empty() {
            for (i, (d, n)) in names.iter().enumerate() {
                c.write(&format!("{d}日 {n}"), r.x + 22.0 + (i % 2) as f32 * 150.0, yy + 12.0 + (i / 2) as f32 * 20.0, 11.5, false, RED.a(0.9));
            }
            yy += 12.0 + names.len().div_ceil(2) as f32 * 20.0;
        }
        let z = b(r.x + 16.0, yy + 6.0, w - 32.0, 32.0);
        button(c, z, "Windowsの通知を開く", mouse, false);
        self.hits.push((z, Hit::Notices));
    }

    fn start(&mut self, c: &mut Canvas, m: &Model, mouse: Option<(f32, f32)>, at: (f32, f32), wide: f32) {
        let w = 640.0;
        let h = (self.tall - BAR - 20.0).min(600.0);
        let r = b((at.0 - w / 2.0).clamp(10.0, wide - w - 10.0), at.1 - h, w, h);
        plate(c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
        self.hits.push((r, Hit::Bar));
        let s = b(r.x + 18.0, r.y + 18.0, w - 36.0, 44.0);
        c.fill(s, 14.0, FIELD);
        c.edge(s, 14.0, 1.6, MAIN.a(0.8));
        glass(c, (s.x + 22.0, s.mid().1), SOFT);
        // 本物の入力欄は、上がりきってから重ねる。打った文字は、その前から受け取っている
        if self.card_t.x > 0.985 {
            self.field = Some(b(s.x + 42.0, s.y + 11.0, s.w - 56.0, 24.0));
        }

        let foot = r.y + h - 50.0;
        c.fill(b(r.x + 18.0, foot, w - 36.0, 1.0), 0.0, WHITE.a(0.1));
        let mut x = r.x + 18.0;
        for (t, bw, hit) in [("Windowsのスタート", 148.0, Hit::Native), ("設定", 62.0, Hit::Settings)] {
            let z = b(x, foot + 9.0, bw, 32.0);
            button(c, z, t, mouse, false);
            self.hits.push((z, hit));
            x += bw + 8.0;
        }
        let z = b(r.x + w - 18.0 - 84.0, foot + 9.0, 84.0, 32.0);
        button(c, z, "電源", mouse, false);
        self.hits.push((z, Hit::Power));

        let (top, end) = (r.y + 74.0, foot - 6.0);
        let room = end - top;
        self.room = room;
        let whole = c.alpha;
        let seen = |y: f32, h: f32| (((y + h).min(end) - y.max(top)) / h).clamp(0.0, 1.0).powi(2);
        let mut y = top - self.roll.x;
        if !m.query.trim().is_empty() {
            let n = m.found.len();
            self.roll_most = (m.rows() as f32 * ROW - room).max(0.0);
            for i in 0..m.rows() {
                let a = seen(y, ROW);
                if a > 0.02 {
                    c.alpha = whole * a;
                    let z = b(r.x + 18.0, y, w - 36.0, ROW - 2.0);
                    let over = mouse.is_some_and(|p| z.has(p));
                    if i == m.pick {
                        c.fill(z, 11.0, MAIN.a(0.22));
                    } else if over {
                        c.fill(z, 11.0, WHITE.a(0.07));
                    }
                    let ic = b(z.x + 10.0, z.mid().1 - 14.0, 28.0, 28.0);
                    let hit = m.row(i);
                    let mut place = None;
                    if let Some(it) = m.found.get(i).and_then(|k| m.items.get(*k)) {
                        self.face(c, it, ic);
                        let t = c.text.fit(&it.name, 14.0 * c.s, true, (z.w - 70.0) * c.s);
                        c.write(&t, z.x + 52.0, z.mid().1, 14.0, i == m.pick, TEXT);
                    } else if let Some(f) = i.checked_sub(n).and_then(|i| m.files.get(i)) {
                        self.face(c, &f.it, ic);
                        let to = b(z.x + z.w - 88.0, z.mid().1 - 14.0, 80.0, 28.0);
                        let show = !f.dir && (over || i == m.pick);
                        let wide = z.w - 64.0 - if show { 92.0 } else { 0.0 };
                        let t = c.text.fit(&f.it.name, 14.0 * c.s, true, wide * c.s);
                        c.write(&t, z.x + 52.0, z.mid().1 - 8.0, 14.0, i == m.pick, TEXT);
                        let t = c.text.fit(&f.place, 11.0 * c.s, false, wide * c.s);
                        c.write(&t, z.x + 52.0, z.mid().1 + 10.0, 11.0, false, SOFT);
                        if show {
                            button(c, to, "場所を見る", mouse, false);
                            place = Some((to, Hit::Place(f.it.id.clone())));
                        }
                    } else {
                        glass(c, ic.mid(), MAIN);
                        let q = c.text.fit(m.query.trim(), 14.0 * c.s, false, 300.0 * c.s);
                        let t = if hit == Hit::Web { format!("「{q}」をウェブで検索") } else if m.suisui { format!("「{q}」をすいすいですべて探す") } else { format!("「{q}」をPCのファイルから探す") };
                        c.write(&t, z.x + 52.0, z.mid().1, 14.0, false, TEXT);
                    }
                    if a > 0.4 {
                        self.hits.push((z, hit));
                        self.hits.extend(place);
                    }
                }
                y += ROW;
            }
            c.alpha = whole;
            return;
        }
        let (cols, cw, ch) = (6usize, (w - 36.0) / 6.0, 86.0);
        let grid = |n: usize| n.div_ceil(cols) as f32 * ch;
        self.roll_most = (30.0 + grid(m.pins.len()) + 40.0 + grid(m.items.len()) - room).max(0.0);
        for (title, list) in [("ピン留め", &m.pins), ("すべてのアプリ", &m.items)] {
            let a = seen(y, 28.0);
            if a > 0.02 {
                c.alpha = whole * a;
                c.write(title, r.x + 26.0, y + 14.0, 12.5, true, SOFT);
            }
            y += 30.0;
            for (i, it) in list.iter().enumerate() {
                let yy = y + (i / cols) as f32 * ch;
                if yy > end {
                    break;
                }
                let a = seen(yy, ch);
                if a < 0.02 {
                    continue;
                }
                c.alpha = whole * a;
                let z = b(r.x + 18.0 + (i % cols) as f32 * cw, yy, cw, ch).grow(-2.0);
                let on = mouse.is_some_and(|p| z.has(p));
                if on {
                    c.fill(z, 12.0, WHITE.a(0.09));
                }
                let k = if on { 40.0 } else { 36.0 };
                self.face(c, it, b(z.mid().0 - k / 2.0, z.y + 28.0 - k / 2.0, k, k));
                let t = c.text.fit(&it.name, 11.5 * c.s, false, (cw - 14.0) * c.s);
                let tw = c.text.width(&t, 11.5 * c.s, false) / c.s;
                c.write(&t, z.mid().0 - tw / 2.0, z.y + 64.0, 11.5, false, TEXT);
                if a > 0.4 {
                    self.hits.push((z, Hit::Item(it.id.clone())));
                }
            }
            y += grid(list.len()) + 10.0;
        }
        c.alpha = whole;
        if m.items.is_empty() {
            c.write("アプリの一覧を読み込んでいます…", r.x + 26.0, end - 24.0, 13.0, false, SOFT);
        }
    }
    fn tray(&mut self, c: &mut Canvas, m: &Model, mouse: Option<(f32, f32)>, at: (f32, f32), wide: f32) {
        let w = 380.0;
        let n = m.tray.len().max(1) as f32;
        let room = (n * ROW).min(self.tall - BAR - 20.0 - 130.0).min(ROW * 9.0);
        let h = room + 124.0;
        let r = b((at.0 - w / 2.0).clamp(10.0, wide - w - 10.0), at.1 - h, w, h);
        plate(c, r, Ink(0x0d, 0x18, 0x1e, 0.98));
        self.hits.push((r, Hit::Bar));
        c.write("裏で動いているアプリ", r.x + 20.0, r.y + 25.0, 15.0, true, TEXT);
        c.write("「メニュー」か右クリックで、終了などを選べます", r.x + 20.0, r.y + 47.0, 11.5, false, SOFT);
        let top = r.y + 64.0;
        let end = top + room;
        self.room = room;
        self.roll_most = (m.tray.len() as f32 * ROW - room).max(0.0);
        if m.tray.is_empty() {
            let s = if m.tray_wait { "調べています…" } else { "見つかりませんでした" };
            let tw = c.text.width(s, 13.0 * c.s, false) / c.s;
            c.write(s, r.mid().0 - tw / 2.0, top + room / 2.0, 13.0, false, SOFT);
        }
        let whole = c.alpha;
        for (i, t) in m.tray.iter().enumerate() {
            let y = top + i as f32 * ROW - self.roll.x;
            let a = (((y + ROW).min(end) - y.max(top)) / ROW).clamp(0.0, 1.0).powi(2);
            if a < 0.02 {
                continue;
            }
            c.alpha = whole * a;
            let z = b(r.x + 12.0, y, w - 24.0, ROW - 2.0);
            if mouse.is_some_and(|p| z.has(p)) {
                c.fill(z, 11.0, WHITE.a(0.07));
            }
            self.face(c, &t.it, b(z.x + 10.0, z.mid().1 - 12.0, 24.0, 24.0));
            let more = b(z.x + z.w - 80.0, z.mid().1 - 14.0, 72.0, 28.0);
            let room = z.w - 46.0 - 90.0;
            let two = !t.tip.is_empty() && t.tip != t.it.name;
            let s = c.text.fit(&t.it.name, 13.5 * c.s, true, room * c.s);
            c.write(&s, z.x + 46.0, z.mid().1 - if two { 8.0 } else { 0.0 }, 13.5, true, TEXT);
            if two {
                let s = c.text.fit(&t.tip, 11.0 * c.s, false, room * c.s);
                c.write(&s, z.x + 46.0, z.mid().1 + 10.0, 11.0, false, SOFT);
            }
            button(c, more, "メニュー", mouse, false);
            if a > 0.4 {
                self.hits.push((z, Hit::Tray(t.it.id.clone())));
                self.hits.push((more, Hit::TrayMenu(t.it.id.clone())));
            }
        }
        c.alpha = whole;
        c.fill(b(r.x + 18.0, end + 6.0, w - 36.0, 1.0), 0.0, WHITE.a(0.1));
        let z = b(r.x + 18.0, end + 16.0, w - 36.0, 32.0);
        button(c, z, "元のタスクバーを出す", mouse, false);
        self.hits.push((z, Hit::Peek));
    }
    fn face(&mut self, c: &mut Canvas, it: &Item, r: Box4) {
        match &it.icon {
            Some(a) => c.art(a, r, 0.0),
            None => {
                self.need.push(it.id.clone());
                c.fill(r, r.w * 0.24, WHITE.a(0.1));
                let ch: String = it.name.chars().take(1).collect();
                let w = c.text.width(&ch, r.w * 0.45 * c.s, true) / c.s;
                c.write(&ch, r.mid().0 - w / 2.0, r.mid().1, r.w * 0.45, true, SOFT);
            }
        }
    }
}

/// 検索の行の高さ
pub const ROW: f32 = 46.0;
/// つまみを押しやすくするための余白
const SLACK: f32 = 11.0;
/// 文字を打つ場所の色。本物の入力欄にも同じ色を使う
pub const FIELD: Ink = Ink(0x1b, 0x2a, 0x32, 1.0);

fn button(c: &mut Canvas, z: Box4, s: &str, mouse: Option<(f32, f32)>, strong: bool) {
    let on = mouse.is_some_and(|p| z.has(p));
    c.fill(z, 10.0, if strong { MAIN } else { WHITE.a(if on { 0.18 } else { 0.08 }) });
    let w = c.text.width(s, 12.5 * c.s, false) / c.s;
    c.write(s, z.mid().0 - w / 2.0, z.mid().1, 12.5, false, TEXT);
}
fn slider(c: &mut Canvas, t: Box4, v: f32, mute: bool, mouse: Option<(f32, f32)>, ink: Ink) {
    let v = v.clamp(0.0, 1.0);
    let ink = if mute { SOFT.a(0.45) } else { ink };
    c.fill(t, t.h / 2.0, WHITE.a(0.15));
    c.fill(b(t.x, t.y, (t.w * v).max(t.h), t.h), t.h / 2.0, ink);
    let k = if mouse.is_some_and(|p| t.grow(SLACK).has(p)) { 8.0 } else { 6.0 };
    c.fill(b(t.x + t.w * v - k, t.mid().1 - k, k * 2.0, k * 2.0), k, if mute { SOFT } else { TEXT });
}
fn number(c: &mut Canvas, right: f32, y: f32, v: f32) {
    let s = format!("{:.0}", v * 100.0);
    let w = c.text.width(&s, 12.5 * c.s, true) / c.s;
    c.write(&s, right - w, y, 12.5, true, TEXT);
}
fn glass(c: &mut Canvas, at: (f32, f32), i: Ink) {
    c.ring((at.0 - 1.0, at.1 - 1.0), 5.0, 1.7, 1.0, i);
    c.line(&[(at.0 + 2.8, at.1 + 2.8), (at.0 + 6.2, at.1 + 6.2)], 1.7, i);
}

fn plate(c: &mut Canvas, r: Box4, ink: Ink) {
    c.plate(r, 22.0, ink);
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
