//! 裏で動いているアプリ（元のタスクバーの「^」の中）を調べる。
//!
//! アプリは、種類が Shell_TrayWnd の窓を探して「アイコンを出して」と頼む。元のタスクバーは中身を教えてくれないので、
//! 一覧を開いたときの1秒半だけ、同じ種類の見えない窓を置き、「もう一度頼んで」と知らせて聞き取る。
//!
//! 約束:
//! - 聞いたものは全部、本物のタスクバーにもそのまま渡す。元のタスクバーの中身は変わらない。
//! - 窓は必ず片付ける。なぎさが落ちても、Windowsが片付ける。
//! - この窓には印（名前）を付けて、タスクバーを戻す仕組みが本物と取り違えないようにする（safe.rs）。
use super::apps::{self, Raw};
use super::feeds::News;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Tray {
    pub key: String,
    pub hwnd: isize,
    pub uid: u32,
    /// アプリが「押されたら、この番号で知らせて」と言ったもの
    pub call: u32,
    pub ver: u32,
    pub tip: String,
    pub name: String,
    pub icon: Option<Raw>,
    pub hidden: bool,
}
/// 自分が「もう一度頼んで」と知らせている間。エクスプローラーが起動し直したのとは違う
pub static ASKING: AtomicBool = AtomicBool::new(false);
const LONG: Duration = Duration::from_millis(1500);

/// アプリから届く頼みごと。32ビットでも64ビットでも、Windowsが同じ形にそろえて送る
struct Said {
    what: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    call: u32,
    icon: isize,
    tip: String,
    state: u32,
    mask: u32,
    ver: u32,
}
fn read(b: &[u8]) -> Option<Said> {
    let n = |at: usize| b.get(at..at + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    if n(0)? != 0x34753423 {
        return None;
    }
    let tip: Vec<u16> = b.get(32..288).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(Said {
        what: n(4)?,
        hwnd: n(12)? as i32 as isize,
        uid: n(16)?,
        flags: n(20)?,
        call: n(24)?,
        icon: n(28)? as i32 as isize,
        tip: String::from_utf16_lossy(&tip),
        state: n(288).unwrap_or(0),
        mask: n(292).unwrap_or(0),
        ver: n(808).unwrap_or(0),
    })
}
/// 聞いたことを一覧に写す。1つでも変わったら true
fn put(list: &mut Vec<Tray>, s: Said, icon: impl Fn(isize) -> Option<Raw>) -> bool {
    const ADD: u32 = 0;
    const MODIFY: u32 = 1;
    const DELETE: u32 = 2;
    const VERSION: u32 = 4;
    let at = list.iter().position(|t| t.hwnd == s.hwnd && t.uid == s.uid);
    match (s.what, at) {
        (DELETE, Some(i)) => drop(list.remove(i)),
        (VERSION, Some(i)) => list[i].ver = s.ver,
        (ADD | MODIFY, _) if s.hwnd != 0 => {
            let i = at.unwrap_or_else(|| {
                list.push(Tray { key: format!("{}:{}", s.hwnd, s.uid), hwnd: s.hwnd, uid: s.uid, call: 0, ver: 0, tip: String::new(), name: String::new(), icon: None, hidden: false });
                list.len() - 1
            });
            let t = &mut list[i];
            if s.flags & 1 != 0 {
                t.call = s.call;
            }
            if s.flags & 2 != 0 {
                t.icon = icon(s.icon).or(t.icon.take());
            }
            if s.flags & 4 != 0 {
                t.tip = s.tip.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("  ");
            }
            if s.flags & 8 != 0 && s.mask & 1 != 0 {
                t.hidden = s.state & 1 != 0;
            }
            list.truncate(80);
        }
        _ => return false,
    }
    true
}

thread_local! {
    static HEARD: RefCell<(Vec<Tray>, bool)> = const { RefCell::new((vec![], false)) };
}
unsafe extern "system" fn ear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // 頼みごとは本物にも渡し、返事もそのまま返す。本物が固まっていても、1秒で切り上げる
    let pass = || {
        let mut r = 0usize;
        if let Some(t) = super::safe::taskbar() {
            SendMessageTimeoutW(t, m, w, l, SMTO_ABORTIFHUNG, 1000, Some(&mut r));
        }
        r as isize
    };
    if m == WM_COPYDATA {
        let r = pass();
        let c = l.0 as *const COPYDATASTRUCT;
        if !c.is_null() && (*c).dwData == 1 && !(*c).lpData.is_null() && (*c).cbData < 8192 {
            if let Some(s) = read(std::slice::from_raw_parts((*c).lpData as *const u8, (*c).cbData as usize)) {
                let add = s.what == 0;
                let new = HEARD.with(|v| v.try_borrow_mut().is_ok_and(|mut v| {
                    let c = put(&mut v.0, s, |i| apps::of_icon(HICON(i as _)));
                    v.1 |= c;
                    c
                }));
                // もう本物に出ているアイコンだと、本物は「だめ」と答える。そのまま返すと、アプリが失敗したと思ってしまう
                if add && new {
                    return LRESULT(1);
                }
            }
        }
        return LRESULT(r);
    }
    if m == WM_COMMAND || m >= WM_USER && m < 0xC000 {
        return LRESULT(pass());
    }
    DefWindowProcW(h, m, w, l)
}

/// 1回分の聞き取り
fn listen(tell: &dyn Fn(Vec<Tray>, bool)) {
    HEARD.take();
    unsafe {
        let Ok(me) = GetModuleHandleW(None) else { return tell(vec![], true) };
        let c = WNDCLASSW { lpfnWndProc: Some(ear), hInstance: me.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&c);
        // 見えない、大きさのない窓。名前が、本物と見分ける印になる
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), super::safe::EAR, WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None) else {
            return tell(vec![], true);
        };
        let top = || {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        };
        top();
        ASKING.store(true, SeqCst);
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        let from = Instant::now();
        let mut raised = from;
        while from.elapsed() < LONG {
            MsgWaitForMultipleObjects(None, false, 60, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            if raised.elapsed() > Duration::from_millis(150) {
                raised = Instant::now();
                top();
            }
            if HEARD.with_borrow_mut(|v| std::mem::take(&mut v.1)) {
                tell(named(HEARD.with_borrow(|v| v.0.clone())), false);
            }
        }
        let _ = DestroyWindow(h);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(me.into()));
    }
    tell(named(HEARD.with_borrow(|v| v.0.clone())), true);
    HEARD.take();
    // 知らせが行き渡ってから戻す
    std::thread::sleep(Duration::from_millis(300));
    ASKING.store(false, SeqCst);
}
/// もういないものと、隠してあるものを除き、アプリの名前を付ける
fn named(v: Vec<Tray>) -> Vec<Tray> {
    let mut v: Vec<Tray> = v.into_iter().filter(|t| !t.hidden && t.call != 0 && unsafe { IsWindow(Some(HWND(t.hwnd as _))) }.as_bool()).map(|mut t| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(HWND(t.hwnd as _), Some(&mut pid)) };
        let path = apps::path_of(pid);
        t.name = apps::described(&path).or_else(|| std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| t.tip.clone());
        if path.to_lowercase().ends_with("\\explorer.exe") && !t.tip.is_empty() {
            t.name = t.tip.clone();
        }
        t
    }).collect();
    v.sort_by_key(|t| apps::norm(&t.name));
    v
}

pub fn thread(ask: Receiver<()>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        while ask.recv().is_ok() {
            while ask.try_recv().is_ok() {}
            listen(&|v, done| tell(News::Tray(v, done)));
        }
    });
}

/// アイコンを押したことを、アプリに伝える。メニューや窓を出すのは、アプリ自身。
/// 管理者として動いているアプリには伝えられず、false になる
pub fn press(t: &Tray, right: bool) -> bool {
    unsafe {
        let h = HWND(t.hwnd as _);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        // これがないと、出たメニューが後ろに隠れたり、よそを押しても消えなかったりする
        let _ = AllowSetForegroundWindow(pid);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let send = |e: u32| {
            let (w, l) = if t.ver >= 4 { ((p.x as u32 & 0xffff) | (p.y as u32) << 16, e | t.uid << 16) } else { (t.uid, e) };
            PostMessageW(Some(h), t.call, WPARAM(w as usize), LPARAM(l as i32 as isize)).is_ok()
        };
        let (down, up, last) = if right { (WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU) } else { (WM_LBUTTONDOWN, WM_LBUTTONUP, WM_USER) };
        send(WM_MOUSEMOVE);
        let ok = send(down) & send(up);
        if t.ver >= 3 {
            send(last);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::*;
    fn said(what: u32, uid: u32, flags: u32, tip: &str) -> Said {
        let mut b = vec![0u8; 964];
        let mut at = |i: usize, v: u32| b[i..i + 4].copy_from_slice(&v.to_le_bytes());
        at(0, 0x34753423);
        at(4, what);
        at(12, 77);
        at(16, uid);
        at(20, flags);
        at(24, 1025);
        at(808, 4);
        tip.encode_utf16().enumerate().for_each(|(i, c)| b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes()));
        read(&b).unwrap()
    }
    #[test]
    fn keeps_a_list() {
        let mut v = vec![];
        put(&mut v, said(0, 1, 7, "Discord\nオンライン"), |_| None);
        put(&mut v, said(0, 2, 7, "Steam"), |_| None);
        put(&mut v, said(4, 1, 0, ""), |_| None);
        put(&mut v, said(1, 1, 4, "Discord"), |_| None);
        assert!(!put(&mut v, said(2, 9, 0, ""), |_| None));
        put(&mut v, said(2, 2, 0, ""), |_| None);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].tip.as_str(), v[0].call, v[0].ver, v[0].hwnd), ("Discord", 1025, 4, 77));
        // 途中で切れたものや、違うものは読まない
        assert!(read(&[0; 10]).is_none() && read(&[1; 964]).is_none() && read(&0x34753423u32.to_le_bytes()).is_none());
    }

    thread_local!(static GOT: RefCell<Vec<(u32, u32)>> = const { RefCell::new(vec![]) });
    unsafe extern "system" fn app(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_APP + 5 {
            GOT.with_borrow_mut(|v| v.push((w.0 as u32, l.0 as u32)));
        } else if m == RegisterWindowMessageW(w!("TaskbarCreated")) {
            icon(h, NIM_ADD);
        }
        DefWindowProcW(h, m, w, l)
    }
    fn icon(h: HWND, what: NOTIFY_ICON_MESSAGE) -> bool {
        unsafe {
            let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 9, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: WM_APP + 5, hIcon: LoadIconW(None, IDI_INFORMATION).unwrap_or_default(), ..Default::default() };
            "ためし".encode_utf16().enumerate().for_each(|(i, c)| n.szTip[i] = c);
            Shell_NotifyIconW(what, &n).as_bool()
        }
    }
    /// 本物のWindowsで、アイコンを出して、聞き取って、押す
    #[test]
    fn hears_real_apps() {
        unsafe {
            let real = super::super::safe::taskbar();
            println!("本物のタスクバー: {real:?}");
            if std::env::var_os("GITHUB_ACTIONS").is_none() {
                return;
            }
            let me = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(app), hInstance: me.into(), lpszClassName: w!("NagisaTrayTest"), ..Default::default() });
            let h = CreateWindowExW(Default::default(), w!("NagisaTrayTest"), w!("x"), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None).unwrap();
            println!("はじめに出す: {}", icon(h, NIM_ADD));
            let (tx, rx) = std::sync::mpsc::channel();
            let t = std::thread::spawn(move || listen(&|v, done| drop(tx.send((v, done, super::super::safe::taskbar().map(|h| h.0 as isize))))));
            let pump = |d: u64| {
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(d) {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            pump(2500);
            t.join().unwrap();
            let all: Vec<_> = rx.try_iter().collect();
            let (v, done, _) = all.last().unwrap();
            assert!(done);
            for t in v {
                println!("裏のアプリ: {} / {} / 版{} / 絵{}", t.name, t.tip, t.ver, t.icon.is_some());
            }
            // 聞いている間も、終わったあとも、本物を見失わない
            assert!(all.iter().all(|a| a.2 == real.map(|h| h.0 as isize)));
            assert_eq!(super::super::safe::taskbar(), real);
            assert_eq!(FindWindowW(w!("Shell_TrayWnd"), None).ok(), real);
            let t = v.iter().find(|t| t.hwnd == h.0 as isize).expect("自分のアイコンが聞こえない");
            assert_eq!((t.tip.as_str(), t.uid, t.icon.is_some()), ("ためし", 9, true));
            assert!(press(t, true));
            pump(100);
            assert_eq!(GOT.take(), [(9, WM_MOUSEMOVE), (9, WM_RBUTTONDOWN), (9, WM_RBUTTONUP)]);
            // 本物のほうにも、変わらず出ている
            println!("本物から消す: {}", icon(h, NIM_DELETE));
            let _ = DestroyWindow(h);
        }
    }
}
