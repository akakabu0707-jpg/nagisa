//! 安全装置。タスクバーに触るコードは、すべてこのファイルにある。
//!
//! 約束:
//! - タスクバーにするのは「窓を一時的に隠す」ことだけ。Windowsの設定やレジストリは変えない。
//!   だから何が起きても、サインアウトか再起動をすれば必ず元に戻る。
//! - 隠すのは、見張り役が生きていると確かめられている間だけ。
//! - 見張り役は別のプロセスで、本体が終わる・固まる・消えるのどれでも、タスクバーを戻す。
use super::conf;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 本体と見張り役が両方から見るメモ。
#[repr(C)]
pub struct Shared {
    /// 本体のプロセス番号
    pub main: AtomicU32,
    /// 本体の画面が動くたびに増える
    pub main_beat: AtomicU64,
    pub guard: AtomicU32,
    pub guard_beat: AtomicU64,
    /// 1の間だけ、本体はタスクバーを隠してよい。見張り役が0にしたら、もう隠せない
    pub may_hide: AtomicU32,
    /// 普通に終わった印
    pub clean: AtomicU32,
}

pub fn shared() -> Option<&'static Shared> {
    static ONE: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    ONE.get_or_init(|| unsafe {
        let h = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size_of::<Shared>() as u32, w!("Local\\NagisaShared1")).ok()?;
        let p = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Shared>());
        (!p.Value.is_null()).then_some(p.Value as usize)
    })
    .map(|p| unsafe { &*(p as *const Shared) })
}

/// tray.rs が少しの間だけ置く、同じ種類の窓の名前。本物のタスクバーには名前がない
pub const EAR: PCWSTR = w!("NagisaEar");
fn is_ear(h: HWND) -> bool {
    let mut b = [0u16; 16];
    // 固まっている窓に聞いても待たされない聞き方
    let n = unsafe { InternalGetWindowText(h, &mut b) }.max(0) as usize;
    b[..n.min(16)] == *unsafe { EAR.as_wide() }
}
/// メイン画面のタスクバー。なぎさ自身の窓とは取り違えない
pub fn taskbar() -> Option<HWND> {
    let mut last = None;
    for _ in 0..16 {
        let h = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), PCWSTR::null()) }.ok().filter(|h| !h.is_invalid())?;
        if !is_ear(h) {
            return Some(h);
        }
        last = Some(h);
    }
    None
}
/// 全部の画面のタスクバー。メイン画面のものが最初
pub fn taskbars() -> Vec<HWND> {
    let mut v: Vec<HWND> = taskbar().into_iter().collect();
    let mut last = None;
    // 数え続けて終わらなくなることがないように、上限を付ける
    for _ in 0..16 {
        match unsafe { FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) } {
            Ok(h) if !h.is_invalid() => {
                v.push(h);
                last = Some(h);
            }
            _ => break,
        }
    }
    v
}
/// メインのタスクバーがあって、全部見えている
pub fn visible() -> bool {
    taskbar().is_some() && taskbars().iter().all(|h| unsafe { IsWindowVisible(*h).as_bool() })
}
pub fn any_visible() -> bool {
    taskbars().iter().any(|h| unsafe { IsWindowVisible(*h).as_bool() })
}
/// 返事を待たないので、エクスプローラーが固まっていてもこちらは固まらない。
pub fn show() {
    for h in taskbars() {
        unsafe {
            let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
    }
}
/// 隠してよい条件がそろっているときだけ隠す。
pub fn hide() -> bool {
    let ok = shared().is_some_and(|s| s.may_hide.load(SeqCst) == 1);
    if ok {
        for h in taskbars() {
            unsafe {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
        // 隠した瞬間に見張り役が禁止へ切り替えていたら、すぐ戻す
        if shared().is_some_and(|s| s.may_hide.load(SeqCst) != 1) {
            show();
            return false;
        }
    }
    ok
}

/// 確実に見えるようになるまで戻し続ける。エクスプローラーがなければ起こす。
pub fn restore_surely(most: Duration) -> bool {
    let t = Instant::now();
    let (mut woke, mut good) = (false, 0);
    while t.elapsed() < most {
        show();
        std::thread::sleep(Duration::from_millis(250));
        good = if visible() { good + 1 } else { 0 };
        if good >= 4 {
            return true;
        }
        if !woke && taskbar().is_none() && t.elapsed() > Duration::from_secs(12) {
            woke = true;
            conf::log("エクスプローラーが見つからないので起動します");
            let win = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
            let _ = std::process::Command::new(format!("{win}\\explorer.exe")).spawn();
        }
    }
    false
}

fn exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// 見張り役を起こす。間に一瞬だけ動くプロセスを挟むので、
/// タスクマネージャーで「プロセスツリーの終了」をされても見張り役は残る。
pub fn start_guard() {
    let me = std::process::id().to_string();
    let _ = std::process::Command::new(exe()).args(["--start-guard", &me]).creation_flags(CREATE_NO_WINDOW.0).spawn();
}
/// この本体の見張り役が、もういるか
pub fn guard_lives() -> bool {
    let Some(p) = shared().map(|s| s.guard.load(SeqCst)).filter(|p| *p != 0) else { return false };
    unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, p).is_ok_and(|h| {
            let live = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
            let _ = CloseHandle(h);
            live
        })
    }
}
pub fn start_guard_step(main: &str) {
    let _ = std::process::Command::new(exe()).args(["--guard", main]).creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0).spawn();
}

/// 相手の印が増え続けているかを、自分の時計で見る。スリープから戻った直後でも慌てない。
#[derive(Clone, Copy)]
pub struct Pulse {
    last: u64,
    still: u32,
    at: Instant,
}
impl Pulse {
    pub fn new() -> Pulse {
        Pulse { last: 0, still: 0, at: Instant::now() }
    }
    /// 印が変わらなかった回数
    pub fn look(&mut self, beat: u64) -> u32 {
        self.look_at(beat, Instant::now())
    }
    /// メニューを開いている間にたまった合図が、閉じたあと一気に来ることがある。
    /// 続けて呼ばれた分は数えないで、本当に時間がたった分だけ数える
    fn look_at(&mut self, beat: u64, now: Instant) -> u32 {
        if beat == self.last && now.saturating_duration_since(self.at) < Duration::from_millis(400) {
            return self.still;
        }
        self.at = now;
        self.still = if beat != self.last { 0 } else { self.still.saturating_add(1) };
        self.last = beat;
        self.still
    }
}

pub const HANG: u32 = 6;

/// 見張り役の仕事。
pub fn guard(main: u32) {
    let Some(s) = shared() else { return };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, main) else {
            // もういない。念のため戻しておく
            restore_surely(Duration::from_secs(20));
            return;
        };
        s.guard.store(std::process::id(), SeqCst);
        // 画面が真っ暗でも手探りで押せる、最後の手段
        let register = || RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_HOME.0 as u32).is_ok();
        let mut key = register();
        conf::log(&format!("見張り開始（非常用キー: {key}）"));
        let mut pulse = Pulse::new();
        let mut why = "";
        while why.is_empty() {
            s.guard_beat.fetch_add(1, SeqCst);
            if !key {
                // 前の見張り役や、ほかのアプリが使っている。空いたらすぐ取る
                key = register();
                if key {
                    conf::log("非常用キーを使えるようになりました");
                }
            }
            let r = MsgWaitForMultipleObjects(Some(&[h]), false, 1000, QS_ALLINPUT);
            if r == WAIT_OBJECT_0 {
                why = if s.clean.load(SeqCst) == main { "終了" } else { "クラッシュ" };
                break;
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_HOTKEY {
                    why = "非常用キー";
                }
            }
            if r == WAIT_TIMEOUT && pulse.look(s.main_beat.load(SeqCst)) >= HANG {
                why = "フリーズ";
            }
        }
        // 次の見張り役がすぐ使えるように、非常用キーを返す
        let _ = UnregisterHotKey(None, 1);
        // 先に「もう隠すな」と書いてから戻す
        if s.main.load(SeqCst) == main || s.main.load(SeqCst) == 0 {
            s.may_hide.store(0, SeqCst);
        }
        show();
        if why == "フリーズ" || why == "非常用キー" {
            let _ = TerminateProcess(h, 3);
            WaitForSingleObject(h, 3000);
            show();
        }
        if why == "非常用キー" {
            conf::set_running(false);
        }
        // もう次の本体が動いているなら、あとはそちらの見張り役に任せる
        if s.main.load(SeqCst) != main && s.main.load(SeqCst) != 0 {
            return;
        }
        let ok = restore_surely(Duration::from_secs(120));
        conf::log(&format!("{why} → タスクバーを戻しました（確認: {ok}）"));
        s.main.compare_exchange(main, 0, SeqCst, SeqCst).ok();
        if matches!(why, "クラッシュ" | "フリーズ") {
            super::say(&format!("なぎさが{why}したので、元のタスクバーに戻しました。\nPCはこのまま普通に使えます。\n\n次になぎさを開くと、お試しモードで始まります。"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn burst_is_not_a_stop() {
        let mut p = Pulse::new();
        let t = Instant::now() + Duration::from_secs(1);
        p.look_at(5, t);
        for _ in 0..100 {
            assert!(p.look_at(5, t + Duration::from_millis(3)) < 2);
        }
        // 本当に止まったときは、これまでと同じ速さで気づく
        let n = (1..=9).map(|i| p.look_at(5, t + Duration::from_millis(500 * i))).last();
        assert_eq!(n, Some(9));
    }
}
