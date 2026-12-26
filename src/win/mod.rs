//! 窓を出して、出来事を受け取り、絵を画面に送る。
mod apps;
mod conf;
mod desk;
mod feeds;
mod find;
mod live;
mod notes;
mod peep;
mod safe;
mod sound;
mod tray;
mod winkey;

use crate::paint::{Art, Ink, Type};
use crate::ui::{self, Card, Hit, Model, Spring, Ui};
use conf::{Conf, Pin};
use feeds::{Ask, Do, News};
use sound::Turn;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("NagisaBar");
const PANE: PCWSTR = w!("NagisaPane");
const BAND: PCWSTR = w!("NagisaBand");
const HOST: PCWSTR = w!("NagisaHost");
const SECONDS: u32 = 15;

pub fn say(s: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(s), w!("なぎさ"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST);
    }
}

enum Ev {
    Move(isize, f32, f32),
    Leave(isize),
    Down(isize),
    Up(isize),
    Right(isize),
    Middle(isize),
    Wheel(isize, f32),
    /// 帯に触れた
    Band(isize),
    Tick,
    /// 速いほうの見回り
    Peep,
    /// 画面のつながりが変わった、スリープから戻った
    Stir,
    Screen,
    Explorer,
    Shell,
    Flash(isize),
    Quit,
    /// 開いているカードから、ほかの窓へ移った
    Away,
    /// 検索の文字が変わった
    Typed,
    Key(u16),
    WinKey,
}
thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) };
    static NAMES: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}
fn push(e: Ev) {
    EVENTS.with_borrow_mut(|v| v.push(e));
}

/// 文字を打つための窓。中に、Windowsの本物の入力欄が1つ入っている。
/// 本物を使うので、日本語入力もいつもどおり動く。
unsafe extern "system" fn host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ACTIVATE if w.0 & 0xffff == 0 => push(Ev::Away),
            WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => push(Ev::Typed),
            WM_CTLCOLOREDIT => {
                let f = ui::FIELD;
                let c = COLORREF(f.0 as u32 | (f.1 as u32) << 8 | (f.2 as u32) << 16);
                let dc = HDC(w.0 as _);
                SetTextColor(dc, COLORREF(0xf6f5f0));
                SetBkColor(dc, c);
                SetDCBrushColor(dc, c);
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_CLOSE => push(Ev::Away),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// 帯の窓。色は窓自身が覚えていて、塗るだけ。
unsafe extern "system" fn band(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let b = CreateSolidBrush(COLORREF(GetWindowLongPtrW(h, GWLP_USERDATA) as u32));
                FillRect(HDC(w.0 as _), &r, b);
                let _ = DeleteObject(b.into());
                LRESULT(1)
            }
            WM_MOUSEMOVE => {
                push(Ev::Band(h.0 as isize));
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// ここでは出来事を積むだけ。メニューを開いている間に呼ばれても、状態が壊れない。
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = h.0 as isize;
        let (x, y) = ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
        match m {
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                push(Ev::Move(me, x, y));
            }
            WM_MOUSELEAVE => push(Ev::Leave(me)),
            WM_LBUTTONDOWN => {
                // メニューを閉じた直後は、マウスの場所を忘れている
                push(Ev::Move(me, x, y));
                push(Ev::Down(me));
            }
            WM_LBUTTONUP => push(Ev::Up(me)),
            WM_RBUTTONUP => {
                // メニューを閉じた直後は、マウスの場所を忘れている
                push(Ev::Move(me, x, y));
                push(Ev::Right(me));
            }
            WM_MBUTTONUP => push(Ev::Middle(me)),
            WM_MOUSEWHEEL => push(Ev::Wheel(me, (w.0 >> 16) as i16 as f32 / 120.0)),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_TIMER if w.0 == 2 => push(Ev::Peep),
            WM_TIMER => {
                // 「生きている」印。画面のスレッドが本当に動いているときだけ増える
                if let Some(s) = safe::shared() {
                    s.main_beat.fetch_add(1, SeqCst);
                }
                push(Ev::Tick);
            }
            WM_DISPLAYCHANGE => {
                push(Ev::Stir);
                push(Ev::Screen);
            }
            WM_POWERBROADCAST => {
                push(Ev::Stir);
                return LRESULT(1);
            }
            WM_SETTINGCHANGE | WM_DPICHANGED => push(Ev::Screen),
            WM_CLOSE => push(Ev::Quit),
            winkey::PRESSED => push(Ev::WinKey),
            WM_QUERYENDSESSION => return LRESULT(1),
            WM_ENDSESSION => {
                if w.0 != 0 {
                    // Windowsの終了。隠したままにしないで、普通に終わった印を付ける
                    if let Some(s) = safe::shared() {
                        s.may_hide.store(0, SeqCst);
                        s.clean.store(std::process::id(), SeqCst);
                    }
                    safe::show();
                    conf::set_running(false);
                    live::fine();
                }
            }
            _ => {
                let (shell, bar) = NAMES.get();
                if m == shell && shell != 0 {
                    push(if w.0 == 0x8006 { Ev::Flash(l.0) } else { Ev::Shell });
                } else if m == bar && bar != 0 {
                    push(Ev::Explorer);
                }
                return DefWindowProcW(h, m, w, l);
            }
        }
        LRESULT(0)
    }
}

struct Screen {
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u8,
    size: (i32, i32),
}
impl Screen {
    fn new(w: i32, h: i32) -> Option<Screen> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok().filter(|_| !bits.is_null())?;
            SelectObject(dc, bmp.into());
            Some(Screen { dc, bmp, bits: bits as _, size: (w, h) })
        }
    }
    fn send(&self, h: HWND, map: &tiny_skia::Pixmap, at: (i32, i32)) -> bool {
        unsafe {
            let out = std::slice::from_raw_parts_mut(self.bits as *mut u32, (self.size.0 * self.size.1) as usize);
            for (o, i) in out.iter_mut().zip(map.data().chunks_exact(4)) {
                *o = u32::from_le_bytes([i[2], i[1], i[0], i[3]]);
            }
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let (pos, size, zero) = (POINT { x: at.0, y: at.1 }, SIZE { cx: self.size.0, cy: self.size.1 }, POINT::default());
            UpdateLayeredWindow(h, None, Some(&pos), Some(&size), Some(self.dc), Some(&zero), COLORREF(0), Some(&b), ULW_ALPHA).is_ok()
        }
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}

/// 画面1枚分のバー
struct Pane {
    hwnd: HWND,
    band: HWND,
    /// 下に敷いた、後ろの窓が透けるガラス
    sheets: live::Sheets,
    peeping: bool,
    ui: Ui,
    map: tiny_skia::Pixmap,
    screen: Screen,
    m: Mon,
    /// 窓の下端。タスクバーを出し入れすると、すべって動く
    foot: Spring,
    card: Option<Card>,
    mouse: Option<(f32, f32)>,
    down: Option<Hit>,
    away: Instant,
    dirty: bool,
    busy: bool,
    full: bool,
    desk: Option<apps::Desk>,
    /// 帯の濃さと色。色は少しずつ変わる
    fade: Spring,
    tone: [f32; 3],
    band_at: (i32, i32, i32, i32, u8, u32),
    /// 引っ込んでいるときに、画面の端を触られた
    reveal: bool,
}

struct Bar {
    /// 時計とお知らせを受け取るだけの、見えない窓
    hwnd: HWND,
    panes: Vec<Pane>,
    lively: bool,
    text: Type,
    /// 文字を打つ窓と、その中の入力欄
    host: HWND,
    edit: HWND,
    font: HFONT,
    host_at: (i32, i32, i32, i32),
    /// カードを開く前に使っていた窓
    before: isize,
    /// つまみをつかんでいる。(画面、つまみ、溝)
    drag: Option<(usize, Hit, crate::paint::Box4)>,
    /// アイコンを押した場所。（画面、アプリ、押した横位置、つかんだところと真ん中のずれ、動かし始めたか）
    carry: Option<(usize, String, f32, f32, bool)>,
    /// 自分で音量を動かした直後は、届いた古い値で戻さない
    held: Instant,
    /// 前の窓と、最大化・最小化の様子
    seen: (isize, bool, bool),
    /// カードを開いた直後。ほかの窓に前面を取られたら、取り返す
    grab: Option<(Instant, u32)>,
    /// Windowsキーを離し終わるのを待って開く
    soon: Option<Instant>,
    /// 探すときの形にした名前
    keys: Vec<String>,
    asked: std::collections::HashSet<String>,
    /// ファイル探しを頼む先と、いま待っている番号
    seek: Sender<(u64, String)>,
    seeking: u64,
    /// 裏のアプリを調べてもらう先と、分かったもの
    hear: Sender<()>,
    behind: Vec<tray::Tray>,
    /// ファイルのアイコン。種類ごとに1つだけ覚える
    kinds: HashMap<String, Rc<Art>>,
    voices: HashMap<String, Rc<Art>>,
    model: Model,
    infos: Vec<apps::Info>,
    desks: Vec<apps::Desk>,
    icons: HashMap<String, Rc<Art>>,
    /// 呼んでいるアプリと、届いた通知の数。そのアプリを前に出したら消える
    alerts: HashMap<String, u32>,
    playing: Option<feeds::Playing>,
    cover: Option<Rc<Art>>,
    bad: u32,
    conf: Conf,
    ask: Sender<Ask>,
    todo: Sender<Do>,
    turn: Sender<Turn>,
    want: Sender<String>,
    desk: Sender<desk::Ask>,
    news: Receiver<News>,
    live: Option<live::Live>,
    peep: peep::Peep,
    /// カーソルが乗っているアイコン（画面、アプリ、いつから）
    hover: Option<(usize, String, Instant)>,
    /// プレビューから離れた時刻
    gone: Option<Instant>,
    /// 押したばかりのアイコン。離れるまで、プレビューを開き直さない
    calm: Option<String>,
    born: Instant,
    backs: Vec<((i32, i32, i32, i32), Rc<crate::glass::Back>)>,
    /// 見張り役の返事を待っている
    arming: Option<(Instant, u64)>,
    /// 始まってすぐ自動で置き換える予定の時刻
    auto: Option<Instant>,
    guard: safe::Pulse,
    confirm: Option<Instant>,
    peek: Option<Instant>,
    /// お試しに戻った直後は、タスクバーが見えるまで気にかける
    heal: Instant,
    hides: u32,
    quit: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Mon {
    pub handle: HMONITOR,
    pub mon: RECT,
    pub work: RECT,
    pub scale: f32,
}
impl Mon {
    /// 下にタスクバーの分の場所が空けてあるか
    fn room(&self) -> bool {
        self.mon.bottom - self.work.bottom >= 24
    }
}
/// つながっている画面。メインが最初
pub fn monitors() -> Vec<Mon> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(h) };
        true.into()
    }
    let mut v: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    let mut v: Vec<(bool, Mon)> = v.into_iter().filter_map(|h| unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(h, &mut i).as_bool().then(|| {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (i.dwFlags & 1 == 0, Mon { handle: h, mon: i.rcMonitor, work: i.rcWork, scale: x.max(96) as f32 / 96.0 })
        })
    }).filter(|(_, m)| m.mon.right > m.mon.left).collect();
    v.sort_by_key(|(second, m)| (*second, m.mon.left, m.mon.top));
    v.into_iter().map(|(_, m)| m).collect()
}
fn canvas(m: &Mon) -> (i32, i32) {
    ((m.mon.right - m.mon.left).clamp(320, (1900.0 * m.scale) as i32), (ui::TALL * m.scale).round() as i32)
}
fn rect_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

impl Pane {
    fn new(m: Mon, lively: bool, apps: &[ui::App]) -> Option<Pane> {
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            let (w, h) = canvas(&m);
            let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, PANE, w!("なぎさ"), WS_POPUP, m.mon.left, m.work.bottom - h, w, h, None, None, Some(inst.into()), None).ok()?;
            let band = CreateWindowExW(ex, BAND, w!(""), WS_POPUP, m.mon.left, m.mon.bottom - 1, 1, 1, None, None, Some(inst.into()), None).ok()?;
            let mut ui = Ui::new();
            ui.lively = lively;
            ui.sync(apps);
            Some(Pane {
                hwnd, band, ui, m, sheets: Default::default(), peeping: false,
                map: tiny_skia::Pixmap::new(w as u32, h as u32)?,
                screen: Screen::new(w, h)?,
                foot: Spring::at(m.work.bottom as f32),
                card: None, mouse: None, down: None, away: Instant::now(), dirty: true, busy: false, full: false, desk: None,
                fade: Spring::default(), tone: [14.0, 22.0, 27.0], band_at: Default::default(), reveal: false,
            })
        }
    }
    fn hidden(&self) -> bool {
        // 場所が空けてある画面では、いつも出ている。ない画面では、最大化した窓の邪魔をしない
        !self.m.room() && self.desk.as_ref().is_some_and(|d| d.zoomed) && !self.reveal && self.card.is_none()
    }
    fn place(&mut self, replaced: bool, peeking: bool) {
        let (mon, s) = (self.m.mon, self.m.scale);
        let to = if self.hidden() {
            mon.bottom + (ui::BAR * 1.6 * s) as i32
        } else if replaced && !peeking {
            mon.bottom
        } else {
            // 元のタスクバーのすぐ上
            let r = safe::taskbars().into_iter().filter(|h| unsafe { MonitorFromWindow(*h, MONITOR_DEFAULTTONULL) } == self.m.handle).map(rect_of).next();
            match r {
                Some(r) if r.bottom >= mon.bottom && r.top > mon.top + (mon.bottom - mon.top) / 2 => r.top.min(self.m.work.bottom),
                _ => self.m.work.bottom,
            }
        } as f32;
        if to != self.foot.to {
            self.foot.to = to;
            self.dirty = true;
        }
        let want = self.m.room() && replaced && !peeking && self.desk.as_ref().is_some_and(|d| d.zoomed);
        if (want as u8 as f32) != self.fade.to {
            self.fade.to = want as u8 as f32;
            self.dirty = true;
        }
        if self.tone_to() != self.tone {
            self.dirty = true;
        }
    }
    fn tone_to(&self) -> [f32; 3] {
        self.desk.as_ref().and_then(|d| d.colour).map_or(self.tone, |c| [c.0 as f32, c.1 as f32, c.2 as f32])
    }
    /// 最大化した窓とバーの間をつなぐ帯。ただの一色の窓なので、とても軽い。
    fn draw_band(&mut self, dt: f32, tucked: bool) -> bool {
        let first = self.fade.x < 0.02;
        let mut busy = self.fade.step(dt, 16.0, 0.004);
        let to = self.tone_to();
        let k = if first { 1.0 } else { 1.0 - (-dt * 20.0).exp() };
        for i in 0..3 {
            self.tone[i] += (to[i] - self.tone[i]) * k;
            if (to[i] - self.tone[i]).abs() < 0.8 {
                self.tone[i] = to[i];
            }
        }
        busy |= self.tone != to;
        let (m, w) = (self.m.mon, self.m.work);
        let c = self.tone[0] as u32 | (self.tone[1] as u32) << 8 | (self.tone[2] as u32) << 16;
        let now = if tucked {
            // 目に見えない細い線。触ると、バーが出てくる
            (m.left, m.bottom - 2, m.right - m.left, 2, 1, 0)
        } else {
            (m.left, w.bottom, m.right - m.left, m.bottom - w.bottom, (self.fade.x.clamp(0.0, 1.0) * 255.0).round() as u8, c)
        };
        let old = self.band_at;
        if now != old && !(now.4 == 0 && old.4 == 0) {
            unsafe {
                if now.4 > 0 {
                    let _ = SetLayeredWindowAttributes(self.band, COLORREF(0), now.4, LWA_ALPHA);
                    if (now.0, now.1, now.2, now.3) != (old.0, old.1, old.2, old.3) || old.4 == 0 {
                        // いつもバーのすぐ下の重なりに置く
                        let _ = SetWindowPos(self.band, Some(self.hwnd), now.0, now.1, now.2, now.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    }
                    if now.5 != old.5 || old.4 == 0 {
                        SetWindowLongPtrW(self.band, GWLP_USERDATA, now.5 as isize);
                        let _ = InvalidateRect(Some(self.band), None, true);
                    }
                } else {
                    let _ = ShowWindow(self.band, SW_HIDE);
                }
            }
            self.band_at = now;
        }
        busy
    }
    /// 大きいカードを出している間だけ、窓を高くする
    fn stretch(&mut self) {
        let s = self.m.scale;
        let tall = if big(&self.card) || self.ui.carded() && self.screen.size.1 > (ui::TALL * s).round() as i32 { ui::TALLER } else { ui::TALL };
        let (w, h) = (self.screen.size.0, ((tall * s).round() as i32).min(self.m.mon.bottom - self.m.mon.top));
        if h != self.screen.size.1 {
            if let (Some(sc), Some(m)) = (Screen::new(w, h), tiny_skia::Pixmap::new(w as u32, h as u32)) {
                if let Some(p) = &mut self.mouse {
                    p.1 += (h - self.screen.size.1) as f32 / s;
                }
                self.screen = sc;
                self.map = m;
            }
        }
    }
    fn at(&self) -> Option<Hit> {
        self.mouse.and_then(|p| self.ui.hit(p).cloned())
    }
}
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.band);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
/// いま使っている窓。なぎさ自身の窓なら、その前に使っていたもの
fn front() -> HWND {
    thread_local!(static LAST: Cell<isize> = const { Cell::new(0) });
    unsafe {
        let f = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(f, Some(&mut pid));
        if pid != std::process::id() {
            LAST.set(f.0 as isize);
        }
        HWND(LAST.get() as _)
    }
}
fn big(c: &Option<Card>) -> bool {
    matches!(c, Some(Card::Mixer | Card::Calendar | Card::Start | Card::Tray))
}
fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Bar {
    fn send_keys(keys: &[VIRTUAL_KEY]) {
        let k = |v: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, dwExtraInfo: winkey::OURS, ..Default::default() } } };
        let v: Vec<_> = keys.iter().map(|v| k(*v, false)).chain(keys.iter().rev().map(|v| k(*v, true))).collect();
        unsafe { SendInput(&v, size_of::<INPUT>() as i32) };
    }
    fn notice(&mut self, a: &str, b: &str) {
        conf::log(&format!("お知らせ: {a}"));
        self.cards(None);
        if let Some(p) = self.panes.first_mut() {
            p.card = Some(Card::Notice(a.into(), b.into()));
            p.away = Instant::now();
        }
    }
    fn all_dirty(&mut self) {
        self.panes.iter_mut().for_each(|p| p.dirty = true);
    }
    /// 全部の画面に同じカードを出す
    fn cards(&mut self, c: Option<Card>) {
        for p in &mut self.panes {
            if p.card != c {
                p.card = c.clone();
                p.dirty = true;
            }
        }
    }

    // ---- 大きいカード ----
    fn show_card(&mut self, n: usize, c: Card) {
        self.unpeek();
        if self.confirm.is_some() {
            return;
        }
        if self.panes[n].card == Some(c.clone()) {
            return self.close_card(true);
        }
        self.close_card(false);
        self.before = front().0 as isize;
        match c {
            Card::Mixer => {
                let _ = self.turn.send(Turn::Open(true));
            }
            Card::Tray => {
                self.model.tray_wait = true;
                let _ = self.hear.send(());
            }
            Card::Start => {
                self.model.query.clear();
                self.model.found.clear();
                self.model.files.clear();
                self.model.suisui = find::suisui().is_some();
                self.asked.clear();
                self.model.pick = 0;
                self.model.pins = self.pins();
                // 前から開きっぱなしの間に入れたアプリも出るように
                let _ = self.want.send(String::new());
                self.font(self.panes[n].m.scale);
            }
            _ => {}
        }
        self.panes[n].card = Some(c);
        self.panes[n].dirty = true;
        unsafe {
            let _ = SetWindowTextW(self.edit, w!(""));
            // 音量やこよみでは、よそを押したことに気づくためだけに使う（見えない）
            let m = self.panes[n].m.mon;
            let _ = SetLayeredWindowAttributes(self.host, COLORREF(0), 1, LWA_ALPHA);
            let _ = SetWindowPos(self.host, Some(HWND_TOPMOST), m.left, m.bottom - 1, 1, 1, SWP_SHOWWINDOW);
            self.host_at = Default::default();
        }
        self.take();
        self.grab = Some((Instant::now(), 0));
        EVENTS.with_borrow_mut(|v| v.retain(|e| !matches!(e, Ev::Away)));
    }
    /// 文字を打てるように、前面に出る
    fn take(&self) {
        unsafe {
            winkey::tap();
            let _ = SetForegroundWindow(self.host);
            let _ = SetFocus(Some(self.edit));
        }
    }
    /// 開いてから0.7秒の間は、前面にいるかを見張る
    fn hold(&mut self) {
        if self.soon.is_some_and(|t| t.elapsed() > Duration::from_millis(40)) {
            self.soon = None;
            let m = unsafe {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY)
            };
            let n = self.panes.iter().position(|p| p.m.handle == m && !p.full).unwrap_or(0);
            self.show_card(n, Card::Start);
        }
        let Some((since, tries)) = self.grab else { return };
        if !self.panes.iter().any(|p| big(&p.card)) {
            self.grab = None;
            return;
        }
        let f = unsafe { GetForegroundWindow() };
        if f != self.host {
            if tries < 8 {
                let mut c = [0u16; 64];
                let n = unsafe { GetClassNameW(f, &mut c) } as usize;
                conf::log(&format!("前面を取り直します（{}回目、相手の種類: {}）", tries + 1, String::from_utf16_lossy(&c[..n])));
                self.grab = Some((since, tries + 1));
                self.take();
            }
        }
        if since.elapsed() > Duration::from_millis(700) {
            self.grab = None;
            if unsafe { GetForegroundWindow() } != self.host {
                conf::log("前面に出られませんでした");
            }
        }
    }
    /// 持ち上げた出口が、ほかの出口の真ん中を越えたら入れ替える
    fn lift(&mut self, n: usize, y: f32) {
        self.held = Instant::now();
        let Some((id, _)) = self.panes[n].ui.lift.clone() else { return };
        self.panes[n].ui.lift = Some((id.clone(), y));
        self.panes[n].dirty = true;
        let Some(me) = self.model.sounds.iter().position(|s| s.id == id) else { return };
        let mid = |i: usize| self.panes[n].ui.boxes.iter().find(|b| b.0 == self.model.sounds[i].id).map(|b| (b.1 + b.2) / 2.0);
        let top = y - 20.0;
        let bottom = self.panes[n].ui.boxes.iter().find(|b| b.0 == id).map_or(y, |b| top + b.2 - b.1);
        if me > 0 && mid(me - 1).is_some_and(|m| top < m) {
            self.model.sounds.swap(me, me - 1);
        } else if me + 1 < self.model.sounds.len() && mid(me + 1).is_some_and(|m| bottom > m) {
            self.model.sounds.swap(me, me + 1);
        }
    }
    /// back: 前に使っていた窓へ戻すか
    fn close_card(&mut self, back: bool) {
        self.drag = None;
        self.panes.iter_mut().for_each(|p| p.ui.lift = None);
        if !self.panes.iter().any(|p| big(&p.card)) {
            return;
        }
        for p in &mut self.panes {
            if big(&p.card) {
                p.card = None;
                p.dirty = true;
            }
        }
        let _ = self.turn.send(Turn::Open(false));
        // 探している途中なら、そこでやめる
        self.seeking = find::next();
        unsafe {
            let ours = GetForegroundWindow() == self.host;
            if back && ours && self.before != 0 {
                let _ = SetForegroundWindow(HWND(self.before as _));
            }
            let _ = ShowWindow(self.host, SW_HIDE);
        }
    }
    fn font(&mut self, s: f32) {
        unsafe {
            let f = CreateFontW(-(16.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, Default::default(), Default::default(), CLEARTYPE_QUALITY, 0, w!("Yu Gothic UI"));
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            let _ = DeleteObject(std::mem::replace(&mut self.font, f).into());
        }
    }
    /// 本物の入力欄を、絵の検索欄の上にぴったり重ねる
    fn put_host(&mut self) {
        let Some(p) = self.panes.iter().find(|p| p.card == Some(Card::Start)) else { return };
        let Some(f) = p.ui.field else { return };
        let (s, (w, h), m) = (p.m.scale, p.screen.size, p.m.mon);
        let x0 = m.left + (m.right - m.left - w) / 2;
        let y0 = p.foot.x.round() as i32 - h;
        let at = (x0 + (f.x * s) as i32, y0 + (f.y * s) as i32, (f.w * s) as i32, (f.h * s) as i32);
        if at != self.host_at {
            self.host_at = at;
            unsafe {
                let _ = SetWindowPos(self.host, Some(HWND_TOPMOST), at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = SetWindowPos(self.edit, None, 0, 0, at.2, at.3, SWP_NOACTIVATE | SWP_NOZORDER);
                let _ = SetLayeredWindowAttributes(self.host, COLORREF(0), 255, LWA_ALPHA);
            }
        }
    }
    fn pins(&self) -> Vec<ui::Item> {
        let p = self.conf.pins.clone().unwrap_or_default();
        self.infos.iter().filter(|i| p.iter().any(|p| p.id == i.id)).map(|i| ui::Item { id: format!("pin:{}", i.id), name: i.name.clone(), icon: self.icons.get(&i.id).cloned() }).collect()
    }
    fn typed(&mut self) {
        let mut b = [0u16; 256];
        let n = unsafe { GetWindowTextW(self.edit, &mut b) } as usize;
        self.model.query = String::from_utf16_lossy(&b[..n]);
        let q = apps::norm(&self.model.query);
        let words: Vec<&str> = q.split_whitespace().collect();
        let mut v: Vec<(usize, usize)> = self.keys.iter().enumerate().filter(|(_, k)| words.iter().all(|w| k.contains(w))).map(|(i, k)| {
            let w = words.first().copied().unwrap_or("");
            // 名前の頭、単語の頭、途中の順
            let rank = if k.starts_with(w) { 0 } else if k.split([' ', '-', '_']).any(|p| p.starts_with(w)) { 1 } else { 2 };
            (rank, i)
        }).collect();
        v.sort_by_key(|(r, i)| (*r, self.keys[*i].len(), *i));
        self.model.found = if words.is_empty() { vec![] } else { v.into_iter().take(if find::worth(&self.model.query) { 8 } else { 30 }).map(|(_, i)| i).collect() };
        self.model.pick = 0;
        self.seeking = find::next();
        if find::worth(&self.model.query) {
            // 続きを打っている間、まだ合っているものは残しておく
            let q = self.model.query.clone();
            self.model.files.retain(|f| find::matches(&f.it.name, &q));
            let _ = self.seek.send((self.seeking, q.trim().to_string()));
        } else {
            self.model.files.clear();
        }
        self.panes.iter_mut().for_each(|p| p.ui.roll = Spring::default());
        self.all_dirty();
    }
    fn key(&mut self, k: u16) {
        let Some(n) = self.panes.iter().position(|p| big(&p.card)) else { return };
        let start = self.panes[n].card == Some(Card::Start);
        let rows = self.model.rows();
        let go = !self.model.query.trim().is_empty();
        match VIRTUAL_KEY(k) {
            VK_ESCAPE => self.close_card(true),
            VK_DOWN if start && go => self.model.pick = (self.model.pick + 1) % rows,
            VK_UP if start && go => self.model.pick = (self.model.pick + rows - 1) % rows,
            VK_RETURN if start && go => {
                let h = match self.model.row(self.model.pick) {
                    // Ctrl+Enter は、開かずに場所を見せる
                    Hit::File(p, false) if unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0 => Hit::Place(p),
                    h => h,
                };
                return self.click(n, h);
            }
            VK_LEFT if self.panes[n].card == Some(Card::Calendar) => self.panes[n].ui.month -= 1,
            VK_RIGHT if self.panes[n].card == Some(Card::Calendar) => self.panes[n].ui.month += 1,
            _ => return,
        }
        let p = self.model.pick;
        if start && go {
            self.panes[n].ui.show_row(p);
        }
        self.all_dirty();
    }
    /// つまみを動かした。見た目はすぐ変えて、Windowsにはあとから伝える
    fn slide(&mut self, x: f32) {
        let Some((_, Hit::Slide(id, voice), t)) = self.drag.clone() else { return };
        let v = (((x - t.x) / t.w).clamp(0.0, 1.0) * 100.0).round() / 100.0;
        self.volume(&id, &voice, v);
    }
    fn volume(&mut self, id: &str, voice: &Option<String>, v: f32) {
        self.held = Instant::now();
        if let Some(s) = self.model.sounds.iter_mut().find(|s| s.id == id) {
            match voice {
                None => {
                    s.volume = v;
                    if s.main {
                        self.model.volume = Some((v, s.mute));
                    }
                }
                Some(k) => s.voices.iter_mut().filter(|x| x.key == *k).for_each(|x| x.volume = v),
            }
        }
        let _ = self.turn.send(Turn::Set(id.into(), voice.clone(), v));
        self.all_dirty();
    }
    fn power(&mut self, n: usize) {
        let v: Vec<_> = ["ロック", "スリープ", "", "サインアウト", "再起動", "シャットダウン"].iter().map(|s| (s.to_string(), false, true)).collect();
        let sure = |s: &str| unsafe { MessageBoxW(None, &HSTRING::from(format!("{s}しますか？\n保存していない作業があれば、先に保存してください。")), w!("なぎさ"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST) == IDYES };
        let run = |a: &[&str]| {
            // 強制終了は付けない。保存していないアプリがあれば、Windowsが止めてくれる
            let win = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
            let _ = std::process::Command::new(format!("{win}\\System32\\shutdown.exe")).args(a).spawn();
        };
        match self.menu(n, &v) {
            Some(0) => unsafe {
                let _ = windows::Win32::System::Shutdown::LockWorkStation();
            },
            Some(1) => {
                std::thread::spawn(|| unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) });
            }
            Some(3) if sure("サインアウト") => run(&["/l"]),
            Some(4) if sure("再起動") => run(&["/r", "/t", "0"]),
            Some(5) if sure("シャットダウン") => run(&["/s", "/t", "0"]),
            _ => {}
        }
    }

    // ---- 置き換え ----
    fn replace(&mut self) {
        if self.model.replaced || self.arming.is_some() {
            return;
        }
        let Some(s) = safe::shared() else { return self.notice("置き換えられませんでした", "見張り役と連絡できないので、タスクバーを残します") };
        self.arming = Some((Instant::now(), s.guard_beat.load(SeqCst)));
        if !safe::guard_lives() {
            safe::start_guard();
        }
    }
    fn arm(&mut self) {
        let (Some((since, beat)), Some(s)) = (self.arming, safe::shared()) else { return };
        // 見張り役の印が2回以上増えて、初めて信用する
        if s.guard_beat.load(SeqCst) >= beat + 2 && s.guard.load(SeqCst) != 0 {
            self.arming = None;
            conf::set_running(true);
            s.may_hide.store(1, SeqCst);
            if !safe::hide() {
                return self.back("置き換えられませんでした", "タスクバーはそのままです");
            }
            conf::log("タスクバーを隠しました");
            self.guard = safe::Pulse::new();
            self.hides = 0;
            self.close_card(false);
            self.model.replaced = true;
            self.cards(None);
            if self.conf.confirmed != Conf::stamp() {
                self.confirm = Some(Instant::now() + Duration::from_secs(SECONDS as u64));
                self.cards(Some(Card::Confirm(SECONDS)));
            }
            self.all_dirty();
        } else if since.elapsed() > Duration::from_secs(10) {
            self.arming = None;
            self.notice("置き換えられませんでした", "見張り役が起きないので、タスクバーを残します");
        }
    }
    /// お試しに戻る。
    fn back(&mut self, a: &str, b: &str) {
        self.close_card(false);
        if let Some(s) = safe::shared() {
            s.may_hide.store(0, SeqCst);
        }
        safe::show();
        conf::set_running(false);
        self.model.replaced = false;
        self.model.peeking = false;
        self.cards(None);
        (self.confirm, self.peek, self.arming, self.auto) = (None, None, None, None);
        self.heal = Instant::now();
        self.all_dirty();
        conf::log(&format!("タスクバーを出しました {b}"));
        if !a.is_empty() {
            self.notice(a, b);
        }
    }
    fn watch(&mut self) {
        self.arm();
        if let Some(t) = self.auto {
            if Instant::now() >= t && safe::visible() {
                self.auto = None;
                self.replace();
            }
        }
        if !self.model.replaced {
            if self.heal.elapsed() < Duration::from_secs(15) && !safe::visible() {
                safe::show();
            }
            return;
        }
        let Some(s) = safe::shared() else { return };
        if s.may_hide.load(SeqCst) != 1 {
            return self.back("元のタスクバーに戻しました", "見張り役の判断で戻しました");
        }
        // 見張り役がいなくなったら、隠したままにしない
        if self.guard.look(s.guard_beat.load(SeqCst)) >= 9 {
            return self.back("元のタスクバーに戻しました", "見張り役が止まったので、安全のために戻しました");
        }
        if self.bad > 30 {
            return self.back("元のタスクバーに戻しました", "バーをうまく描けないので、安全のために戻しました");
        }
        if let Some(t) = self.confirm {
            let left = t.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
            if left == 0 {
                return self.back("元のタスクバーに戻しました", "「使う」が押されなかったので戻しました。もう一度試せます");
            }
            self.cards(Some(Card::Confirm(left)));
        }
        if self.peek.is_some_and(|t| t.elapsed() > Duration::from_secs(30)) && self.panes.iter().all(|p| p.mouse.is_none()) {
            self.toggle_peek();
        }
        if self.peek.is_none() && safe::any_visible() {
            // エクスプローラーが自分で出し直すことがある
            safe::hide();
            self.hides += 1;
            if self.hides <= 5 || self.hides % 100 == 0 {
                conf::log(&format!("もう一度隠しました（{}回目）", self.hides));
            }
        }
    }
    fn toggle_peek(&mut self) {
        self.model.peeking = !self.model.peeking;
        if self.model.peeking {
            self.peek = Some(Instant::now());
            safe::show();
        } else {
            self.peek = None;
            safe::hide();
        }
        self.all_dirty();
    }

    // ---- 画面 ----
    fn place(&mut self) {
        let now = monitors();
        let key = |m: &Mon| (m.mon.left, m.mon.top, m.mon.right, m.mon.bottom, m.scale.to_bits());
        if now.is_empty() {
            // 画面が切れている間。つながるのを待つ
            return;
        }
        if now.len() != self.panes.len() || now.iter().zip(&self.panes).any(|(a, b)| key(a) != key(&b.m)) {
            conf::log(&format!("画面の構成: {}", now.iter().map(|m| format!("{}x{} 倍率{} 空き{}", m.mon.right - m.mon.left, m.mon.bottom - m.mon.top, m.scale, m.mon.bottom - m.work.bottom)).collect::<Vec<_>>().join(" / ")));
            self.close_card(false);
            let cards: Vec<_> = self.panes.iter().map(|p| p.card.clone()).collect();
            self.panes.clear();
            for (i, m) in now.iter().enumerate() {
                if let Some(mut p) = Pane::new(*m, self.lively, &self.model.apps) {
                    p.card = cards.get(i).cloned().flatten();
                    self.panes.push(p);
                }
            }
            if self.panes.is_empty() {
                self.bad = 99;
            }
            let _ = self.ask.send(Ask::Look);
        }
        let (r, k) = (self.model.replaced, self.model.peeking);
        for (p, m) in self.panes.iter_mut().zip(now) {
            p.m = m;
            let me = (m.mon.left, m.mon.top, m.mon.right, m.mon.bottom);
            p.desk = self.desks.iter().find(|d| d.mon == me).cloned();
            p.place(r, k);
        }
    }
    /// ゲームや動画が画面いっぱいのときは、その画面からいなくなる。
    fn full(&mut self) {
        let f = front();
        let mut c = [0u16; 64];
        let n = unsafe { GetClassNameW(f, &mut c) } as usize;
        let shell = matches!(String::from_utf16_lossy(&c[..n]).as_str(), "#32769" | "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame" | "NagisaBar" | "NagisaPane" | "NagisaBand");
        let mut gone = false;
        for p in &mut self.panes {
            let full = p.desk.as_ref().is_some_and(|d| d.full) || !f.is_invalid() && !shell && apps::covers(f, &p.m.mon);
            // 確認の途中では隠れない。押すボタンが見えなくなってしまう
            let full = full && self.confirm.is_none();
            if full != p.full {
                p.full = full;
                conf::log(&format!("{}（前の窓: {}、画面から: {}）", if full { "全画面なので引っこみます" } else { "全画面が終わったので出てきます" }, String::from_utf16_lossy(&c[..n]), p.desk.as_ref().is_some_and(|d| d.full)));
                unsafe {
                    let _ = ShowWindow(p.hwnd, if full { SW_HIDE } else { SW_SHOWNOACTIVATE });
                    if full {
                        p.sheets.hide();
                        let _ = ShowWindow(p.band, SW_HIDE);
                        p.band_at = Default::default();
                    }
                }
                p.dirty = true;
                gone |= full && matches!(p.card, Some(Card::Windows(_)));
            }
        }
        if gone {
            self.unpeek();
        }
    }
    fn raise(&self) {
        if self.panes.iter().any(|p| big(&p.card) || matches!(p.card, Some(Card::Windows(_)))) {
            return;
        }
        for p in self.panes.iter().filter(|p| !p.full) {
            unsafe {
                let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                let _ = SetWindowPos(p.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
                // 上から、バー、ガラス、帯の順。ガラスは帯の色も透かす
                let _ = SetWindowPos(p.band, Some(p.hwnd), 0, 0, 0, 0, f);
                p.sheets.raise(p.hwnd);
            }
        }
    }
    fn draw(&mut self, dt: f32) {
        let mut broken = false;
        for p in self.panes.iter_mut().filter(|p| (p.dirty || p.busy) && !p.full) {
            p.stretch();
            let dt2 = if self.lively { dt } else { 10.0 };
            let tucked = p.hidden();
            let mut moving = p.foot.step(dt2, 16.0, 0.3);
            let band = p.band_at;
            moving |= p.draw_band(dt2, tucked);
            if band != p.band_at {
                p.sheets.raise(p.hwnd);
            }
            self.model.card = p.card.clone();
            let mon = p.m.mon;
            // 使えるPCでは、いつも同じガラスで通す。後ろに窓が来ても来なくても、質感は切り替わらない
            let live = self.live.is_some();
            let back = self.backs.iter().find(|b| b.0 == (mon.left, mon.top, mon.right, mon.bottom)).map(|b| b.1.clone());
            self.text.behind = back.map(|b| crate::glass::Behind {
                back: b,
                at: (((mon.right - mon.left - p.screen.size.0) / 2) as f32, p.foot.to - mon.top as f32 - p.screen.size.1 as f32),
                tone: p.tone,
                fade: p.fade.x,
                low: live as u8 as f32,
                high: live as u8 as f32,
            });
            p.busy = p.ui.frame(&self.model, p.mouse, dt, &mut p.map, &mut self.text, p.m.scale) | moving;
            p.dirty = false;
            let (w, h) = p.screen.size;
            let m = p.m.mon;
            let x = m.left + (m.right - m.left - w) / 2;
            let at = (x, p.foot.x.round() as i32 - h);
            let ok = p.screen.send(p.hwnd, &p.map, at);
            if let Some(l) = &self.live {
                if let Err(e) = p.sheets.lay(l, &self.text.clear, at, p.hwnd) {
                    conf::log(&format!("窓を透かすガラスをやめました: {e}"));
                    broken = true;
                }
            }
            if matches!(p.card, Some(Card::Windows(_))) || p.peeping {
                p.peeping = !p.ui.views.is_empty();
                self.peep.show(&p.ui.views, at);
            }
            self.bad = if ok { 0 } else { self.bad + 1 };
            unsafe {
                if !IsWindowVisible(p.hwnd).as_bool() {
                    let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            for id in std::mem::take(&mut p.ui.need) {
                if self.asked.insert(id.clone()) {
                    let _ = self.want.send(id);
                }
            }
        }
        self.put_host();
        if broken {
            self.no_live();
        }
    }
    fn no_live(&mut self) {
        self.panes.iter_mut().for_each(|p| {
            p.sheets = Default::default();
        });
        self.live = None;
        live::fine();
        self.all_dirty();
    }

    // ---- 窓のプレビュー ----
    fn peeking_at(&self) -> Option<(usize, String)> {
        self.panes.iter().enumerate().find_map(|(i, p)| if let Some(Card::Windows(id)) = &p.card { Some((i, id.clone())) } else { None })
    }
    fn unpeek(&mut self) {
        self.gone = None;
        for p in self.panes.iter_mut().filter(|p| matches!(p.card, Some(Card::Windows(_)))) {
            p.card = None;
            p.dirty = true;
        }
        self.peep.show(&[], (0, 0));
    }
    fn peek_at(&mut self, n: usize, id: String) {
        if self.confirm.is_some() || self.panes[n].full {
            return;
        }
        self.unpeek();
        self.panes[n].card = Some(Card::Windows(id));
        self.panes[n].dirty = true;
        self.views();
    }
    /// 窓が増えた、閉じた、名前が変わった、などを反映する
    fn views(&mut self) {
        let Some((n, id)) = self.peeking_at() else { return };
        let f = front().0 as isize;
        let v: Vec<ui::View> = self.info(&id).map(|i| i.windows).unwrap_or_default().into_iter().filter(|w| unsafe { IsWindow(Some(HWND(w.hwnd as _))).as_bool() }).map(|w| ui::View {
            front: w.hwnd == f,
            small: unsafe { IsIconic(HWND(w.hwnd as _)).as_bool() },
            hwnd: w.hwnd,
            title: w.title,
        }).collect();
        if v.is_empty() {
            return self.unpeek();
        }
        if v != self.model.views {
            self.model.views = v;
            self.panes[n].dirty = true;
        }
    }
    /// アイコンに少し乗せていると開き、離れると閉じる。待っている間は true
    fn hovering(&mut self) -> bool {
        if self.carry.is_some() {
            return false;
        }
        let open = self.peeking_at();
        if open.is_some() || self.hover.is_some() {
            // 「離れた」の知らせは遅れることがあるので、今の場所を直接見る
            let mut c = POINT::default();
            if unsafe { GetCursorPos(&mut c) }.is_ok() {
                for p in &mut self.panes {
                    let (w, h) = p.screen.size;
                    let x = c.x - (p.m.mon.left + (p.m.mon.right - p.m.mon.left - w) / 2);
                    let y = c.y - (p.foot.x.round() as i32 - h);
                    let at = ((0..w).contains(&x) && (0..h).contains(&y)).then(|| (x as f32 / p.m.scale, y as f32 / p.m.scale));
                    if p.mouse.is_some() && at.is_none_or(|q| p.ui.hit(q).is_none()) {
                        p.mouse = None;
                        p.away = Instant::now();
                        p.dirty = true;
                    }
                }
            }
        }
        let on = self.panes.iter().enumerate().find_map(|(i, p)| match p.at() {
            Some(Hit::App(id)) if p.down.is_none() => Some((i, id)),
            _ => None,
        }).filter(|(_, id)| self.infos.iter().any(|i| i.id == *id && !i.windows.is_empty()));
        if self.calm.is_some() && self.calm.as_ref() != on.as_ref().map(|o| &o.1) {
            self.calm = None;
        }
        // ほかのカードを出している間は、邪魔をしない
        let free = self.confirm.is_none() && self.drag.is_none() && self.carry.is_none() && self.panes.iter().all(|p| matches!(p.card, None | Some(Card::Windows(_) | Card::Notice(..))));
        let on = on.filter(|o| free && self.calm.as_ref() != Some(&o.1));
        match (&on, &self.hover) {
            (Some(a), Some(b)) if (a.0, &a.1) == (b.0, &b.1) => {}
            (Some(a), _) => self.hover = Some((a.0, a.1.clone(), Instant::now())),
            (None, _) => self.hover = None,
        }
        if let Some((n, id, t)) = self.hover.clone() {
            let same = open.as_ref().is_some_and(|o| (o.0, &o.1) == (n, &id));
            if same {
                self.gone = None;
                return false;
            }
            if t.elapsed() < Duration::from_millis(if open.is_some() { 70 } else { 380 }) {
                return true;
            }
            self.peek_at(n, id);
            return false;
        }
        let Some((n, id)) = open else { return false };
        let p = &self.panes[n];
        let stay = p.mouse.is_some_and(|m| p.ui.sill.is_some_and(|r| r.grow(8.0).has(m))) || matches!(p.at(), Some(Hit::App(i)) if i == id);
        if stay {
            self.gone = None;
            return false;
        }
        if self.gone.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(280) {
            self.unpeek();
            return false;
        }
        true
    }

    // ---- 中身 ----
    fn apps(&mut self) {
        let f = front().0 as isize;
        if let Some(i) = self.infos.iter().find(|i| i.windows.iter().any(|w| w.hwnd == f)) {
            self.alerts.remove(&i.id);
        }
        let v: Vec<ui::App> = self.infos.iter().map(|i| ui::App {
            id: i.id.clone(),
            name: i.name.clone(),
            icon: self.icons.get(&i.id).cloned(),
            open: i.windows.len(),
            active: i.windows.iter().any(|w| w.hwnd == f),
            news: {
                // 窓の名前に数を書くアプリなら、それがいちばん正しい
                let told = if crate::news::browser(&i.id) { 0 } else { i.windows.iter().map(|w| crate::news::count(&w.title)).max().unwrap_or(0) };
                let here = i.windows.iter().any(|w| w.hwnd == f);
                if here { None } else if told > 0 { Some(told) } else { self.alerts.get(&i.id).copied() }
            },
        }).collect();
        let same = v.len() == self.model.apps.len() && v.iter().zip(&self.model.apps).all(|(a, b)| a.id == b.id && a.open.min(1) == b.open.min(1) && a.active == b.active && a.news == b.news && a.icon.is_some() == b.icon.is_some());
        self.views();
        if !same {
            self.panes.iter_mut().for_each(|p| p.ui.sync(&v));
            self.model.apps = v;
            self.all_dirty();
        }
    }
    /// 覚えた並びに直す。知らないアプリは後ろへ
    fn arrange(&mut self) {
        let o = &self.conf.order;
        if !o.is_empty() {
            self.infos.sort_by_key(|i| o.iter().position(|x| *x == i.id).unwrap_or(usize::MAX));
        }
    }
    /// アイコンをつかんで動かす。となりを越えるたびに、その場で入れ替わる
    fn carry(&mut self, x: f32) {
        let Some((n, id, from, off, going)) = self.carry.clone() else { return };
        if !going {
            // 押したときの少しのぶれでは動かさない
            if (x - from).abs() < 7.0 {
                return;
            }
            self.unpeek();
            self.hover = None;
            self.calm = Some(id.clone());
            if let Some(c) = &mut self.carry {
                c.4 = true;
            }
        }
        let Some(p) = self.panes.get_mut(n) else { return };
        let wide = p.screen.size.0 as f32 / p.m.scale;
        let mid = x - off;
        p.ui.carry = Some((id.clone(), mid));
        p.dirty = true;
        let to = p.ui.place_of(mid, wide);
        let Some(now) = self.infos.iter().position(|i| i.id == id) else { return };
        let to = to.min(self.infos.len() - 1);
        if to != now {
            let i = self.infos.remove(now);
            self.infos.insert(to, i);
            // 今は出ていないアプリの順番も忘れない。前にいたとなりの近くに残す
            let mut v: Vec<String> = self.infos.iter().map(|i| i.id.clone()).collect();
            let mut before: Option<String> = None;
            for o in self.conf.order.clone() {
                if !v.contains(&o) {
                    let at = before.as_ref().and_then(|b| v.iter().position(|x| x == b)).map_or(0, |i| i + 1);
                    v.insert(at, o.clone());
                }
                before = Some(o);
            }
            v.truncate(200);
            self.conf.order = v;
            self.panes.iter_mut().for_each(|p| p.ui.shuffled());
            self.apps();
        }
    }
    /// 離した。動かしていたなら true
    fn put_down(&mut self) -> bool {
        let Some((n, id, .., going)) = self.carry.take() else { return false };
        if going {
            // 離した直後に、プレビューを開かない
            self.calm = Some(id);
            if let Some(p) = self.panes.get_mut(n) {
                p.ui.carry = None;
                p.down = None;
            }
            self.conf.save();
            self.all_dirty();
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        going
    }
    fn media(&mut self) {
        let m = self.playing.as_ref().map(|p| {
            let at = p.at + if p.playing { p.seen.elapsed().as_secs_f32() } else { 0.0 };
            ui::Media {
                title: p.title.clone(),
                artist: p.artist.clone(),
                tint: self.cover.as_ref().map_or(Ink(0x4c, 0xc9, 0xd9, 1.0), |c| c.colour()),
                art: self.cover.clone(),
                playing: p.playing,
                rest: p.rest && !p.playing,
                at: if p.len > 0.0 { at.min(p.len) } else { at },
                len: p.len,
            }
        });
        let key = |m: &Option<ui::Media>, open: bool| m.as_ref().map(|m| (m.title.clone(), m.artist.clone(), m.playing, m.rest, m.art.as_ref().map(Rc::as_ptr), if open { m.at as u32 } else { 0 }));
        let other = key(&m, false) != key(&self.model.media, false);
        let second = key(&m, true) != key(&self.model.media, true);
        for p in &mut self.panes {
            let open = p.card == Some(Card::Media);
            p.dirty |= other || open && second;
            if m.is_none() && open {
                p.card = None;
            }
        }
        self.model.media = m;
    }
    fn clock(&mut self) {
        let t = unsafe { GetLocalTime() };
        let time = format!("{}:{:02}", t.wHour, t.wMinute);
        let today = (t.wYear as i32, t.wMonth as i32, t.wDay as i32);
        self.model.today = today;
        let date = format!("{}/{}（{}）", t.wMonth, t.wDay, ["日", "月", "火", "水", "木", "金", "土"][t.wDayOfWeek as usize % 7]);
        if (&time, &date) != (&self.model.time, &self.model.date) {
            (self.model.time, self.model.date) = (time, date);
            self.all_dirty();
        }
    }
    fn receive(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Apps(mut v, d) => {
                    for i in &mut v {
                        if let Some(a) = i.icon.take().and_then(|r| r.art()) {
                            self.icons.insert(i.id.clone(), Rc::new(a));
                        }
                    }
                    self.infos = v;
                    self.arrange();
                    self.apps();
                    if d != self.desks {
                        self.desks = d;
                        self.place();
                        self.all_dirty();
                        self.full();
                    }
                }
                News::Tray(v, done) => {
                    // 調べている途中は、前に分かったものを消さないで足していく
                    if done || v.len() >= self.behind.len() {
                        self.model.tray = v.iter().map(|t| ui::Behind {
                            it: ui::Item { id: t.key.clone(), name: t.name.clone(), icon: t.icon.as_ref().and_then(|r| r.art()).map(Rc::new) },
                            tip: t.tip.clone(),
                        }).collect();
                        self.behind = v;
                    }
                    self.model.tray_wait = !done;
                    self.all_dirty();
                }
                News::Notes(v) => {
                    let f = front().0 as isize;
                    for n in v {
                        let i = self.infos.iter().find(|i| crate::news::fits(&n.from, &n.name, &i.id, &i.name));
                        // 中身は書かず、どのアプリかだけを残す
                        conf::log(&format!("通知が届きました: {}（{}）", n.from, if i.is_some() { "印を付けます" } else { "バーにないアプリ" }));
                        if let Some(i) = i.filter(|i| !i.windows.iter().any(|w| w.hwnd == f)) {
                            *self.alerts.entry(i.id.clone()).or_insert(0) += 1;
                        }
                    }
                    self.apps();
                }
                News::Load(c, m, g) => {
                    let r = |x: f32| (x * 100.0).round() as i32;
                    if (r(c), r(m), g.map(r)) != (r(self.model.cpu), r(self.model.mem), self.model.gpu.map(r)) {
                        self.all_dirty();
                    }
                    (self.model.cpu, self.model.mem, self.model.gpu) = (c, m, g);
                }
                News::Sound(h) => {
                    for (k, i) in h.icons {
                        if let Some(a) = i.art() {
                            self.voices.insert(k, Rc::new(a));
                        }
                    }
                    if let Some(w) = h.wishes {
                        self.conf.wishes = w;
                        self.conf.save();
                    }
                    if self.drag.is_some() || self.panes.iter().any(|p| p.ui.lift.is_some()) || self.held.elapsed() < Duration::from_millis(600) {
                        continue;
                    }
                    self.model.volume = h.main;
                    if let Some(mut o) = h.outs {
                        // 自分で決めた並びがあれば、その順に
                        o.sort_by_key(|o| self.conf.outs.iter().position(|i| *i == o.id).unwrap_or(usize::MAX));
                        self.model.sounds = o.into_iter().map(|o| ui::Sound {
                            id: o.id, name: o.name, volume: o.volume, mute: o.mute, main: o.main,
                            voices: o.voices.into_iter().map(|v| ui::Voice { icon: self.voices.get(&v.key).cloned(), key: v.key, name: v.name, volume: v.volume, mute: v.mute, live: v.live }).collect(),
                        }).collect();
                    }
                    self.all_dirty();
                }
                News::Items(v) => {
                    let old: HashMap<String, Rc<Art>> = self.model.items.drain(..).filter_map(|i| Some((i.id, i.icon?))).collect();
                    self.keys = v.iter().map(|(_, n)| apps::norm(n)).collect();
                    self.model.items = v.into_iter().map(|(id, name)| ui::Item { icon: old.get(&id).cloned(), id, name }).collect();
                    if self.model.query.trim().is_empty() {
                        self.model.found.clear();
                    } else {
                        self.typed();
                    }
                    self.all_dirty();
                }
                News::Say(a, b) => {
                    if self.confirm.is_none() {
                        self.notice(&a, &b);
                    }
                }
                News::Files(g, v) if g == self.seeking => {
                    // 下のほうの行を選んでいたら、選んだままにする
                    let low = self.model.pick >= self.model.found.len() + self.model.files.len();
                    let was = self.model.files.len();
                    self.model.files = v.into_iter().map(|h| ui::File { it: ui::Item { icon: self.kinds.get(&kind(&h.path, h.dir)).cloned(), id: h.path, name: h.name }, place: h.place, dir: h.dir }).collect();
                    if low {
                        self.model.pick = self.model.pick + self.model.files.len() - was;
                    }
                    self.model.pick = self.model.pick.min(self.model.rows() - 1);
                    self.all_dirty();
                }
                News::Files(..) => {}
                News::Icon(id, i) if self.model.files.iter().any(|f| f.it.id == id) => {
                    if let (Some(a), Some(k)) = (i.and_then(|r| r.art()).map(Rc::new), self.model.files.iter().find(|f| f.it.id == id).map(|f| kind(&id, f.dir))) {
                        if self.kinds.len() > 60 {
                            self.kinds.clear();
                        }
                        self.model.files.iter_mut().filter(|f| kind(&f.it.id, f.dir) == k).for_each(|f| f.it.icon = Some(a.clone()));
                        self.kinds.insert(k, a);
                        self.all_dirty();
                    }
                }
                News::Icon(id, i) => {
                    if let (Some(a), Some(x)) = (i.and_then(|r| r.art()), self.model.items.iter_mut().find(|x| x.id == id)) {
                        x.icon = Some(Rc::new(a));
                        self.all_dirty();
                    }
                }
                News::Glass(v) => {
                    self.backs = v.into_iter().map(|(r, b)| (r, Rc::new(b))).collect();
                    self.all_dirty();
                }
                News::Media(p) => {
                    if let Some(p) = &p {
                        if let Some(a) = &p.art {
                            self.cover = a.as_ref().and_then(|r| r.art()).map(Rc::new);
                        }
                    }
                    self.playing = p;
                    self.media();
                }
            }
        }
    }

    // ---- 操作 ----
    fn pane(&self, h: isize) -> Option<usize> {
        self.panes.iter().position(|p| p.hwnd.0 as isize == h || p.band.0 as isize == h)
    }
    fn info(&self, id: &str) -> Option<apps::Info> {
        self.infos.iter().find(|i| i.id == id).cloned()
    }
    fn launch(&mut self, i: &apps::Info) {
        self.panes.iter_mut().for_each(|p| p.ui.hop(&i.id));
        self.all_dirty();
        apps::open(&i.launch);
    }
    fn click(&mut self, n: usize, h: Hit) {
        match h {
            Hit::Start | Hit::Search => self.show_card(n, Card::Start),
            Hit::Volume => self.show_card(n, Card::Mixer),
            Hit::Clock => self.show_card(n, Card::Calendar),
            Hit::Native => {
                self.close_card(true);
                Self::send_keys(&[VK_LWIN]);
            }
            Hit::Notices => {
                self.close_card(true);
                Self::send_keys(&[VK_LWIN, VK_N]);
            }
            Hit::Settings => {
                self.close_card(false);
                apps::open("ms-settings:");
            }
            Hit::SoundSettings => {
                self.close_card(false);
                apps::open("ms-settings:sound");
            }
            Hit::Item(id) => {
                self.close_card(false);
                match id.strip_prefix("pin:").and_then(|i| self.info(i)) {
                    Some(i) if i.windows.is_empty() => self.launch(&i),
                    Some(i) => apps::toggle(i.windows[0].hwnd, false),
                    None => apps::open(&id),
                }
            }
            Hit::File(p, dir) => {
                self.close_card(false);
                if dir {
                    find::enter(&p);
                } else {
                    apps::open(&p);
                }
            }
            Hit::Place(p) => {
                self.close_card(false);
                find::show(&p);
            }
            Hit::Web => {
                let q = encode(self.model.query.trim());
                self.close_card(false);
                apps::open(&format!("https://www.google.com/search?q={q}"));
            }
            Hit::Files => {
                let q = self.model.query.trim().to_string();
                self.close_card(false);
                if !find::all(&q) {
                    apps::open(&format!("search-ms:query={}", encode(&q)));
                }
            }
            Hit::Power => {
                self.close_card(false);
                self.power(n);
            }
            Hit::Use(id) => {
                self.held = Instant::now();
                self.model.sounds.iter_mut().for_each(|s| s.main = s.id == id);
                let _ = self.turn.send(Turn::Use(id));
            }
            Hit::Mute(id, v) => {
                self.held = Instant::now();
                if let Some(s) = self.model.sounds.iter_mut().find(|s| s.id == id) {
                    match &v {
                        None => {
                            s.mute = !s.mute;
                            if s.main {
                                self.model.volume = Some((s.volume, s.mute));
                            }
                        }
                        Some(k) => s.voices.iter_mut().filter(|x| x.key == *k).for_each(|x| x.mute = !x.mute),
                    }
                }
                let _ = self.turn.send(Turn::Mute(id, v));
            }
            Hit::Slide(..) | Hit::Grip(_) => {}
            Hit::Month(0) => self.panes[n].ui.month = 0,
            Hit::Month(d) => self.panes[n].ui.month += d,
            Hit::Stats => apps::open("taskmgr.exe"),
            Hit::Window(h) => {
                self.unpeek();
                apps::toggle(h, false);
            }
            Hit::Shut(h) => unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Hit::App(id) => {
                self.close_card(false);
                let many = self.info(&id).is_some_and(|i| i.windows.len() > 1);
                if many {
                    // どの窓にするかを、プレビューから選んでもらう
                    if self.peeking_at() != Some((n, id.clone())) {
                        self.peek_at(n, id);
                    }
                    return self.all_dirty();
                }
                self.unpeek();
                self.hover = None;
                self.calm = Some(id.clone());
                if let Some(i) = self.info(&id) {
                    match &i.windows[..] {
                        [] => self.launch(&i),
                        [w] => apps::toggle(w.hwnd, front().0 as isize == w.hwnd),
                        _ => {}
                    }
                }
            }
            Hit::Media => {
                self.close_card(false);
                let p = &mut self.panes[n];
                p.card = if p.card == Some(Card::Media) { None } else { Some(Card::Media) };
                p.away = Instant::now();
            }
            Hit::Prev => drop(self.todo.send(Do::Prev)),
            Hit::Next => drop(self.todo.send(Do::Next)),
            Hit::Play => {
                // 返事を待たずに見た目を変えておく。違っていたら、すぐ直る
                if let Some(p) = &mut self.playing {
                    if p.playing {
                        p.at += p.seen.elapsed().as_secs_f32();
                    }
                    p.seen = Instant::now();
                    p.playing = !p.playing;
                    p.rest = false;
                }
                self.media();
                let _ = self.todo.send(Do::Toggle);
            }
            Hit::Peek => {
                self.close_card(false);
                self.toggle_peek();
            }
            Hit::TrayOpen => self.show_card(n, Card::Tray),
            Hit::Tray(k) => self.behind(&k, false),
            Hit::TrayMenu(k) => self.behind(&k, true),
            Hit::Replace => self.replace(),
            Hit::Keep => {
                self.conf.confirmed = Conf::stamp();
                self.conf.save();
                self.confirm = None;
                if autostart() && blocked() {
                    self.notice("自動起動がWindows側でオフです", "右クリック →「PCを起動したら自動で始める」から設定を開けます");
                } else {
                    self.notice("これからよろしく！", "困ったら Ctrl + Alt + Home で、いつでも元のタスクバーに戻せます");
                }
                conf::log("「使う」が押されました");
            }
            Hit::Revert => self.back("", ""),
            Hit::Close => self.panes[n].card = None,
            Hit::Bar => {}
        }
        self.all_dirty();
    }
    /// 裏のアプリを開くか、そのアプリのメニューを出す
    fn behind(&mut self, key: &str, menu: bool) {
        let Some(t) = self.behind.iter().find(|t| t.key == key).cloned() else { return };
        self.close_card(false);
        if !tray::press(&t, menu) {
            self.notice("このアプリには伝えられませんでした", "管理者として動いているか、もう終わっています。「^」→「元のタスクバーを出す」からなら操作できます");
        }
        self.all_dirty();
    }
    /// 選ばれた番号を返す。名前が空なら区切り線。(名前, チェック, 選べるか)
    fn menu(&mut self, at: usize, items: &[(String, bool, bool)]) -> Option<usize> {
        unsafe {
            let m = CreatePopupMenu().ok()?;
            for (i, (s, check, on)) in items.iter().enumerate() {
                let f = if s.is_empty() { MF_SEPARATOR } else { MF_STRING | if *check { MF_CHECKED } else { MF_UNCHECKED } | if *on { MF_ENABLED } else { MF_GRAYED } };
                let _ = AppendMenuW(m, f, i + 1, &HSTRING::from(s.replace('&', "&&")));
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // これがないと、よそを押してもメニューが閉じない
            let _ = SetForegroundWindow(self.hwnd);
            let y = (self.panes[at].foot.x - ui::BAR * self.panes[at].m.scale) as i32;
            let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN | TPM_CENTERALIGN, p.x, y.min(p.y), None, self.hwnd, None).0;
            let _ = DestroyMenu(m);
            self.panes.iter_mut().for_each(|p| p.mouse = None);
            self.all_dirty();
            (n > 0).then(|| n as usize - 1)
        }
    }
    fn desktop(&mut self, at: usize) {
        let line = || (String::new(), false, true);
        let mut v = vec![
            ("アイコンの並びを自動で守る".to_string(), !self.conf.noicons, true),
            ("今の並びを覚える".into(), false, true),
            ("覚えた並びに戻す".into(), false, true),
            line(),
        ];
        v.extend(crate::sea::Hour::ALL.iter().map(|h| (format!("背景をなぎさにする（{}）", h.2), false, true)));
        v.push(("元の背景に戻す".into(), false, desk::painted()));
        let ask = match self.menu(at, &v) {
            Some(0) => {
                self.conf.noicons = !self.conf.noicons;
                self.conf.save();
                desk::Ask::Watch(!self.conf.noicons)
            }
            Some(1) => desk::Ask::Remember,
            Some(2) => desk::Ask::PutBack,
            Some(k @ 4..=6) => desk::Ask::Paint(crate::sea::Hour::ALL[k - 4].0),
            Some(7) => desk::Ask::Unpaint,
            _ => return,
        };
        let _ = self.desk.send(ask);
    }
    fn right(&mut self, at: usize, h: Hit) {
        self.unpeek();
        self.hover = None;
        if let Hit::App(id) = &h {
            self.calm = Some(id.clone());
        }
        let h = if matches!(h, Hit::Window(_) | Hit::Shut(_)) { return } else { h };
        if self.confirm.is_some() {
            return;
        }
        if let Hit::Tray(k) | Hit::TrayMenu(k) = &h {
            return self.behind(k, true);
        }
        let line = || (String::new(), false, true);
        if let Hit::App(id) = &h {
            let Some(i) = self.info(id) else { return };
            let mut pins = self.conf.pins.clone().unwrap_or_default();
            let pinned = pins.iter().position(|p| p.id == *id);
            let n = i.windows.len();
            let mut v: Vec<_> = i.windows.iter().map(|w| (short(&w.title), false, true)).collect();
            v.push(if n > 0 { line() } else { (i.name.clone(), false, false) });
            v.push((if n > 0 { "もう1つ開く" } else { "開く" }.into(), false, true));
            v.push(("バーに固定".into(), pinned.is_some(), true));
            v.push(line());
            v.push((if n > 1 { "窓をすべて閉じる" } else { "窓を閉じる" }.into(), false, n > 0));
            match self.menu(at, &v) {
                Some(k) if k < n => apps::toggle(i.windows[k].hwnd, false),
                Some(k) if k == n + 1 => self.launch(&i),
                Some(k) if k == n + 2 => {
                    match pinned {
                        Some(p) => drop(pins.remove(p)),
                        None => pins.push(Pin { id: i.id.clone(), launch: i.launch.clone(), name: i.name.clone() }),
                    }
                    self.conf.pins = Some(pins.clone());
                    self.conf.save();
                    let _ = self.ask.send(Ask::Pins(pins));
                }
                Some(k) if k == n + 4 => i.windows.iter().for_each(|w| unsafe {
                    let _ = PostMessageW(Some(HWND(w.hwnd as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }),
                _ => {}
            }
            return;
        }
        let r = self.model.replaced;
        let sure = self.conf.confirmed == Conf::stamp();
        let auto = autostart();
        let v = [
            (if r { "お試しに戻す（元のタスクバーを出す）" } else { "タスクバーを置き換える" }.into(), false, true),
            (if auto && blocked() { "PCを起動したら自動で始める（Windows側でオフ。押すと設定を開く）" } else { "PCを起動したら自動で始める" }.into(), auto && !blocked(), sure || auto),
            ("Windowsキーでも、なぎさのスタートを開く".into(), self.conf.winkey, true),
            ("ガラスの質感".into(), !self.conf.noglass, true),
            ("後ろの窓もガラスに透かす".into(), self.live.is_some(), !self.conf.noglass),
            line(),
            ("タスクマネージャー".into(), false, true),
            ("Windowsの設定".into(), false, true),
            line(),
            ("デスクトップ（アイコンの並び・背景）…".into(), false, true),
            line(),
            ("安全テスト：わざとクラッシュさせる".into(), false, true),
            ("安全テスト：わざとフリーズさせる".into(), false, true),
            ("記録を開く".into(), false, true),
            ("アップデートする".into(), false, updater().is_some()),
            line(),
            ("なぎさを終了".into(), false, true),
        ];
        match self.menu(at, &v) {
            Some(0) if r => self.back("", ""),
            Some(0) => self.replace(),
            Some(1) if auto && blocked() => apps::open("ms-settings:startupapps"),
            Some(1) => set_autostart(!auto),
            Some(2) => {
                self.conf.winkey = !self.conf.winkey;
                self.conf.save();
                conf::log(&format!("Windowsキーで開く: {}", self.conf.winkey));
            }
            Some(3) => {
                self.conf.noglass = !self.conf.noglass;
                self.conf.save();
                let _ = self.desk.send(desk::Ask::Glass(!self.conf.noglass));
                self.no_live();
                if !self.conf.noglass && !self.conf.nolive {
                    self.live = live::Live::new();
                }
            }
            Some(4) => {
                self.conf.nolive = self.live.is_some();
                self.conf.save();
                self.no_live();
                if !self.conf.nolive {
                    self.live = live::Live::new();
                    self.born = Instant::now();
                    if self.live.is_none() {
                        self.notice("後ろの窓は透かせませんでした", "壁紙のガラスのまま使えます。理由は、右クリック →「記録を開く」にあります");
                    }
                }
            }
            Some(6) => apps::open("taskmgr.exe"),
            Some(7) => apps::open("ms-settings:"),
            Some(11) => {
                conf::log("安全テスト：クラッシュ");
                unsafe {
                    let _ = TerminateProcess(GetCurrentProcess(), 0xdead);
                }
            }
            Some(12) => {
                conf::log("安全テスト：フリーズ");
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            Some(13) => apps::open(&conf::dir().join("log.txt").to_string_lossy()),
            Some(14) => {
                if let Some(u) = updater() {
                    conf::log("アップデートを始めます");
                    apps::open(&u.to_string_lossy());
                }
            }
            Some(16) => self.quit = true,
            Some(9) => self.desktop(at),
            _ => {}
        }
    }
    fn handle(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => {
                if let Some((n, ..)) = &self.drag {
                    let s = self.panes.get(*n).map_or(1.0, |p| p.m.scale);
                    self.slide(x / s);
                }
                if let Some(n) = self.pane(h) {
                    let p = &mut self.panes[n];
                    p.mouse = Some((x / p.m.scale, y / p.m.scale));
                    p.dirty = true;
                    if p.ui.lift.is_some() {
                        let y = y / p.m.scale;
                        self.lift(n, y);
                    } else if self.carry.as_ref().is_some_and(|c| c.0 == n) {
                        let x = x / self.panes[n].m.scale;
                        self.carry(x);
                    }
                }
            }
            Ev::Leave(h) => {
                if let Some(n) = self.pane(h) {
                    let p = &mut self.panes[n];
                    (p.mouse, p.down) = (None, None);
                    p.away = Instant::now();
                    p.dirty = true;
                }
            }
            Ev::Down(h) => {
                if let Some(n) = self.pane(h) {
                    let p = &mut self.panes[n];
                    p.down = p.at();
                    if let (Some(Hit::Grip(id)), Some(m)) = (p.down.clone(), p.mouse) {
                        unsafe { SetCapture(p.hwnd) };
                        p.ui.lift = Some((id, m.1));
                        p.dirty = true;
                        self.held = Instant::now();
                    } else if let (Some(Hit::App(id)), Some(m)) = (p.down.clone(), p.mouse) {
                        unsafe { SetCapture(p.hwnd) };
                        let mid = p.ui.middle(&id).unwrap_or(m.0);
                        self.carry = Some((n, id, m.0, m.0 - mid, false));
                    } else if let (Some(h @ Hit::Slide(..)), Some(m)) = (p.down.clone(), p.mouse) {
                        if let Some(t) = p.ui.track(&h) {
                            unsafe { SetCapture(p.hwnd) };
                            self.drag = Some((n, h, t));
                            self.slide(m.0);
                        }
                    }
                }
            }
            Ev::Up(h) => {
                if self.put_down() {
                    return;
                }
                if self.panes.iter_mut().any(|p| p.ui.lift.take().is_some()) {
                    self.held = Instant::now();
                    // つながっていない出口の順番も忘れないように、後ろに残す
                    let mut v: Vec<String> = self.model.sounds.iter().map(|s| s.id.clone()).collect();
                    v.extend(self.conf.outs.iter().filter(|o| !v.contains(o)).cloned().collect::<Vec<_>>());
                    self.conf.outs = v;
                    self.conf.save();
                    self.all_dirty();
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                if self.drag.take().is_some() {
                    self.held = Instant::now();
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                if let Some(n) = self.pane(h) {
                    let hit = self.panes[n].at();
                    if let (Some(a), Some(b)) = (self.panes[n].down.take(), hit) {
                        if a == b {
                            self.click(n, a);
                        }
                    }
                }
            }
            Ev::Right(h) => {
                if let Some((n, hit)) = self.pane(h).and_then(|n| Some((n, self.panes[n].at()?))) {
                    self.right(n, hit);
                }
            }
            Ev::Middle(h) => {
                if let Some(Hit::Window(w)) = self.pane(h).and_then(|n| self.panes[n].at()) {
                    self.click(0, Hit::Shut(w));
                }
                if let Some(Hit::App(id)) = self.pane(h).and_then(|n| self.panes[n].at()) {
                    if let Some(i) = self.info(&id) {
                        self.launch(&i);
                    }
                }
            }
            Ev::Wheel(h, d) => {
                let Some(n) = self.pane(h).or_else(|| self.panes.iter().position(|p| big(&p.card))) else { return };
                // 音量はホイールでは変えない。うっかり変わってしまうため
                if big(&self.panes[n].card) {
                    self.panes[n].ui.scroll(-d * 90.0);
                    self.panes[n].dirty = true;
                }
            }
            Ev::Away => {
                // 開いた直後に取られたときは、閉じずに取り返す
                if self.grab.is_none() {
                    self.close_card(false);
                }
            }
            Ev::Typed => self.typed(),
            Ev::Key(k) => self.key(k),
            Ev::WinKey => self.soon = Some(Instant::now()),
            Ev::Band(h) => {
                if let Some(n) = self.pane(h) {
                    let (r, k) = (self.model.replaced, self.model.peeking);
                    let p = &mut self.panes[n];
                    if p.hidden() {
                        p.reveal = true;
                        p.away = Instant::now();
                        p.place(r, k);
                    }
                }
            }
            Ev::Tick => {
                // 離したことが伝わらなかったとき（ほかの窓に割り込まれたなど）に、つかんだままにしない
                if self.carry.is_some() && unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
                    self.put_down();
                }
                self.clock();
                self.media();
                for p in &mut self.panes {
                    let idle = |s: f32| p.mouse.is_none() && p.away.elapsed().as_secs_f32() > s;
                    if idle(1.5) {
                        p.reveal = false;
                    }
                    if idle(3.0) && p.card == Some(Card::Media) || idle(12.0) && matches!(p.card, Some(Card::Notice(..))) {
                        p.card = None;
                        p.dirty = true;
                    }
                }
                if self.live.is_some() && self.born.elapsed().as_secs() == 30 {
                    live::fine();
                }
                self.watch();
                self.place();
                self.full();
                self.raise();
                self.apps();
                // ゲームの間と、お試しの間は、Windowsキーに関わらない
                winkey::set(self.conf.winkey && self.model.replaced && !self.panes.iter().any(|p| p.full), self.hwnd);
            }
            Ev::Peep => {
                // 最大化はWindowsが知らせてくれないので、前の窓だけを軽く見ておく
                let f = front();
                let now = unsafe { (f.0 as isize, IsZoomed(f).as_bool(), IsIconic(f).as_bool()) };
                if now != self.seen {
                    self.seen = now;
                    let _ = self.ask.send(Ask::Turned);
                }
            }
            Ev::Screen => self.place(),
            // 自分で「もう一度頼んで」と知らせたとき
            Ev::Explorer if tray::ASKING.load(SeqCst) => {}
            Ev::Explorer => {
                conf::log("エクスプローラーが起動し直しました");
                let _ = self.desk.send(desk::Ask::Stir);
            }
            Ev::Stir => {
                let _ = self.desk.send(desk::Ask::Stir);
            }
            Ev::Shell => {
                let _ = self.ask.send(Ask::Look);
                self.full();
                self.apps();
            }
            Ev::Flash(h) => {
                if h != front().0 as isize {
                    let i = self.infos.iter().find(|i| i.windows.iter().any(|w| w.hwnd == h)).map(|i| i.id.clone()).or_else(|| {
                        let o = apps::owner_of(h);
                        self.infos.iter().find(|i| i.id == o).map(|i| i.id.clone())
                    });
                    if let Some(i) = i {
                        self.alerts.entry(i).or_insert(0);
                    }
                }
                self.apps();
            }
            Ev::Quit => self.quit = true,
        }
    }

    fn run(&mut self) {
        let mut last = Instant::now();
        while !self.quit {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    // 入力欄での特別なキー。日本語の変換中のキーは、別の番号で来るので混ざらない
                    if m.message == WM_KEYDOWN && (m.hwnd == self.edit || m.hwnd == self.host) && matches!(VIRTUAL_KEY(m.wParam.0 as u16), VK_ESCAPE | VK_UP | VK_DOWN | VK_RETURN) {
                        push(Ev::Key(m.wParam.0 as u16));
                        continue;
                    }
                    if m.message == WM_KEYDOWN && m.hwnd == self.edit && matches!(VIRTUAL_KEY(m.wParam.0 as u16), VK_LEFT | VK_RIGHT) {
                        push(Ev::Key(m.wParam.0 as u16));
                    }
                    // 入力欄の上でのホイールは、一覧を送る
                    if m.message == WM_MOUSEWHEEL && (m.hwnd == self.edit || m.hwnd == self.host) {
                        push(Ev::Wheel(0, (m.wParam.0 >> 16) as i16 as f32 / 120.0));
                        continue;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            for e in EVENTS.take() {
                self.handle(e);
            }
            self.receive();
            self.hold();
            let waiting = self.hovering();
            let busy = |b: &Bar| b.panes.iter().any(|p| p.busy && !p.full);
            if self.panes.iter().any(|p| (p.dirty || p.busy) && !p.full) && !self.quit {
                let t = Instant::now();
                // 止まっていた後の最初の1こまで、動きが飛ばないように
                let dt = if busy(self) { (t - last).as_secs_f32() } else { 1.0 / 120.0 };
                last = t;
                self.draw(dt);
                if busy(self) {
                    // 画面の書き換えに合わせる。120Hzなら120回/秒
                    unsafe {
                        let _ = DwmFlush();
                    }
                    if t.elapsed() < Duration::from_millis(3) {
                        std::thread::sleep(Duration::from_millis(7));
                    }
                    continue;
                }
            }
            unsafe {
                MsgWaitForMultipleObjectsEx(None, if self.grab.is_some() || self.soon.is_some() || waiting { 30 } else { 1000 }, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
        winkey::set(false, self.hwnd);
        self.back("", "");
        if let Some(s) = safe::shared() {
            s.clean.store(std::process::id(), SeqCst);
        }
        live::fine();
        conf::log("終了しました");
        // 見張り役も戻してくれるが、自分でも確かめてから終わる
        safe::restore_surely(Duration::from_secs(4));
    }
}

fn short(s: &str) -> String {
    let t: String = s.chars().take(60).collect();
    if t.len() < s.len() { t + "…" } else { t }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Nagisa"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}
/// 作ったときのフォルダーに update.bat があれば、メニューから更新できる
fn updater() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("update.bat")).filter(|p| p.is_file())
}
/// タスクマネージャーなどで、Windows側から自動起動を止められている
fn blocked() -> bool {
    let mut b = [0u8; 12];
    let mut n = b.len() as u32;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("Nagisa"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_ok() && n > 0 && b[0] & 1 == 1 }
}
/// エクスプローラーが始まってからの秒数。サインインしてから何秒で起こされたかの目安
fn since_signin() -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    unsafe {
        let mut p = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut p));
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p).ok()?;
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        let ok = GetProcessTimes(h, a, b, c, d).is_ok();
        let _ = CloseHandle(h);
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        ok.then(|| n(windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime()).saturating_sub(n(t[0])) / 10_000_000)
    }
}
fn set_autostart(on: bool) {
    unsafe {
        if on {
            let v = format!("\"{}\" --auto", std::env::current_exe().unwrap_or_default().display());
            let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Nagisa"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Nagisa"));
        }
    }
    conf::log(&format!("自動で始める: {on}"));
}

pub fn main() {
    let a: Vec<String> = std::env::args().collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a.get(1..).unwrap_or(&[]) {
        ["--start-guard", p] => return safe::start_guard_step(p),
        ["--guard", p] => return safe::guard(p.parse().unwrap_or(0)),
        ["--restore"] => return restore(),
        ["--quit"] => return quit(),
        _ => {}
    }
    let auto = a.contains(&"--auto");
    let updated = a.contains(&"--updated");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let one = CreateMutexW(None, false, w!("Local\\NagisaOne"));
        if one.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            // お知らせを出している間に、席をふさがない
            if let Ok(h) = one {
                let _ = CloseHandle(h);
            }
            if auto {
                conf::log(&format!("自動で起こされましたが、もう動いていました（サインインから{}秒）", since_signin().unwrap_or(0)));
            } else {
                say("なぎさはもう動いています。\n終わらせるには、バーを右クリックして「なぎさを終了」を選んでください。");
            }
            return;
        }
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    // パニックしたら、何より先にタスクバーを戻す
    std::panic::set_hook(Box::new(|i| {
        if let Some(s) = safe::shared() {
            s.may_hide.store(0, SeqCst);
        }
        safe::show();
        conf::log(&format!("パニック: {i}"));
    }));
    let crashed = conf::running();
    conf::set_running(false);
    // 前回の後始末。隠れたままなら、ここで戻る
    if !safe::visible() {
        safe::show();
    }
    conf::log(&format!("開始 {}（自動: {auto}、前回の異常終了: {crashed}、サインインから{}秒）", env!("CARGO_PKG_VERSION"), since_signin().unwrap_or(0)));
    conf::log(&format!("自動で始める設定: {}、Windows側で止められている: {}", autostart(), blocked()));
    if updated {
        // 置き場所が変わったら、自動で始めるほうも新しい場所に直す
        apps::shortcut();
        if autostart() {
            set_autostart(true);
        }
    }
    match start(auto, updated, crashed) {
        Some(mut b) => b.run(),
        None => {
            conf::log("画面を用意できませんでした");
            say("画面を用意できませんでした。タスクバーはそのままです。");
        }
    }
}

/// アップデート用。動いているなぎさと見張り役が、全部終わるまで待つ。
fn quit() {
    let Some(s) = safe::shared() else { return };
    let old = [s.main.load(SeqCst), s.guard.load(SeqCst)];
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for p in old.into_iter().filter(|p| *p != 0 && *p != std::process::id()) {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, p) {
                WaitForSingleObject(h, 20_000);
                let _ = CloseHandle(h);
            }
        }
    }
    safe::show();
}

/// 「もとに戻す」用。何度実行しても安全。
fn restore() {
    if let Some(s) = safe::shared() {
        s.may_hide.store(0, SeqCst);
    }
    safe::show();
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    let ok = safe::restore_surely(Duration::from_secs(30));
    conf::set_running(false);
    conf::log(&format!("--restore（確認: {ok}）"));
    if !ok {
        say("タスクバーを戻せませんでした。\nCtrl + Shift + Esc でタスクマネージャーを開き、「エクスプローラー」を右クリックして「再起動」を選んでください。");
    }
}

fn start(auto: bool, updated: bool, crashed: bool) -> Option<Bar> {
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&c);
        RegisterClassW(&WNDCLASSW { lpszClassName: PANE, ..c });
        RegisterClassW(&WNDCLASSW { lpszClassName: BAND, lpfnWndProc: Some(band), ..c });
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("なぎさ"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).ok()?;
        RegisterClassW(&WNDCLASSW { lpszClassName: HOST, lpfnWndProc: Some(host), ..c });
        let host = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, HOST, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None).ok()?;
        let edit = CreateWindowExW(Default::default(), w!("EDIT"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 1, 1, Some(host), None, Some(inst.into()), None).ok()?;
        if let Some(s) = safe::shared() {
            s.main.store(std::process::id(), SeqCst);
            s.may_hide.store(0, SeqCst);
            s.clean.store(0, SeqCst);
            s.guard.store(0, SeqCst);
        }
        NAMES.set((RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated"))));
        let _ = RegisterShellHookWindow(hwnd);
        SetTimer(Some(hwnd), 1, 500, None);
        SetTimer(Some(hwnd), 2, 100, None);

        let mut conf = Conf::load();
        let (tx, news) = channel();
        let to = hwnd.0 as isize;
        let tell = move |tx: Sender<News>| {
            move |n: News| {
                let _ = tx.send(n);
                let _ = PostMessageW(Some(HWND(to as _)), WM_APP, WPARAM(0), LPARAM(0));
            }
        };
        let (ask, r) = channel();
        feeds::windows_thread(r, tell(tx.clone()));
        let (todo, r) = channel();
        feeds::media_thread(r, tell(tx.clone()));
        let (turn, r) = channel();
        sound::thread(conf.wishes.clone(), r, tell(tx.clone()));
        let (want, r) = channel();
        feeds::items_thread(r, tell(tx.clone()));
        feeds::load_thread(tell(tx.clone()));
        notes::thread(tell(tx.clone()));
        let (hear, r) = channel();
        tray::thread(r, tell(tx.clone()));
        let (seek, r) = channel();
        find::thread(r, tell(tx.clone()));
        let (desk, r) = channel();
        desk::thread(!conf.noicons, !conf.noglass, r, tell(tx));

        if conf.pins.is_none() {
            conf.pins = Some(apps::import());
            conf.save();
        }
        let _ = ask.send(Ask::Pins(conf.pins.clone().unwrap_or_default()));

        let mut on = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default());
        // Shiftを押しながら開くと、必ずお試しで始まる
        let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
        let go = (updated || conf.confirmed == Conf::stamp()) && !crashed && !shift;
        let fonts = [
            &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\YuGothM.ttc#1", "C:\\Windows\\Fonts\\meiryo.ttc#2", "C:\\Windows\\Fonts\\malgun.ttf", "C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\seguisym.ttf"][..],
            &["C:\\Windows\\Fonts\\seguisb.ttf", "C:\\Windows\\Fonts\\YuGothB.ttc#1", "C:\\Windows\\Fonts\\meiryob.ttc#2"][..],
        ];
        let mut b = Bar {
            hwnd,
            panes: vec![],
            lively: on.as_bool(),
            text: Type::new(fonts),
            model: Model { apps: vec![], media: None, cpu: 0.0, mem: 0.0, volume: None, date: String::new(), time: String::new(), replaced: false, peeking: false, card: None, gpu: None, sounds: vec![], items: vec![], pins: vec![], query: String::new(), found: vec![], files: vec![], suisui: false, pick: 0, today: (2026, 1, 1), tray: vec![], tray_wait: false, views: vec![] },
            infos: vec![],
            desks: vec![],
            icons: HashMap::new(),
            alerts: HashMap::new(),
            playing: None,
            cover: None,
            bad: 0,
            conf,
            ask,
            todo,
            turn,
            want,
            desk,
            host,
            edit,
            font: HFONT::default(),
            host_at: Default::default(),
            before: 0,
            drag: None,
            carry: None,
            held: Instant::now(),
            seen: Default::default(),
            grab: None,
            soon: None,
            keys: vec![],
            asked: Default::default(),
            seek,
            seeking: 0,
            hear,
            behind: vec![],
            kinds: HashMap::new(),
            voices: HashMap::new(),
            news,
            live: None,
            peep: Default::default(),
            hover: None,
            gone: None,
            calm: None,
            born: Instant::now(),
            backs: vec![],
            arming: None,
            auto: go.then(|| Instant::now() + Duration::from_secs(if auto { 5 } else { 1 })),
            guard: safe::Pulse::new(),
            confirm: None,
            peek: None,
            heal: Instant::now(),
            hides: 0,
            quit: false,
        };
        peep::Peep::class();
        if !b.conf.noglass && !b.conf.nolive {
            b.live = live::Live::new();
        }
        b.clock();
        b.place();
        if b.panes.is_empty() {
            return None;
        }
        b.panes.iter_mut().for_each(|p| p.foot = Spring::at(p.foot.to));
        if crashed {
            b.notice("お試しモードで始めました", "前回うまく終わらなかったので、念のためタスクバーを残しています");
        } else if !go {
            b.notice("なぎさへようこそ", "いまはお試し中です。右端の「置き換える」を押すと、タスクバーと入れ替わります");
        }
        conf::log(&format!("置き換え予定: {go}"));
        b.draw(1.0 / 60.0);
        Some(b)
    }
}
/// アイコンを使い回す単位。exeなど、1つずつ違うものは場所そのもの
fn kind(path: &str, dir: bool) -> String {
    if dir {
        return "/".into();
    }
    let e = std::path::Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if ["exe", "lnk", "ico", "url", "scr", "cur"].contains(&e.as_str()) { path.to_string() } else { format!(".{e}") }
}
