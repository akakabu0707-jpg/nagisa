//! Windowsキーだけを押して離したときに、なぎさのスタートを開く（入れたときだけ動く）。
//!
//! 約束: キーは1つも止めない、変えない。見ているのは「Windowsキーだけで終わったか」だけで、
//! 何を打ったかは覚えないし、書き出さない。
//! このスレッドはキーを見る以外に何もしない。もし固まっても、Windowsが自動で外してくれる。
//! なぎさが終われば、その瞬間になくなる。
use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static THREAD: AtomicU32 = AtomicU32::new(0);
/// 知らせる相手の窓
static TO: AtomicIsize = AtomicIsize::new(0);
/// 知らせの番号
pub const PRESSED: u32 = WM_APP + 1;
/// 何の働きもない番号のキー。これと一緒に押されたことにすると、Windowsのスタートは開かない
pub const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
pub const OURS: usize = 0x6e61_6769;

thread_local! {
    static ALONE: Cell<bool> = const { Cell::new(false) };
}

/// 何の働きもないキーを1回押す。
/// 前面に出てよいのは「最後に入力をしたアプリ」だけなので、前に出る直前にも使う。
pub fn tap() {
    let key = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: NOTHING, dwFlags: f, dwExtraInfo: OURS, ..Default::default() } } };
    unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32;
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if win && down {
                    // 押し続けると何度も来る。ほかのキーが一緒なら、組み合わせの操作とみなす
                    let other = [VK_CONTROL, VK_MENU, VK_SHIFT].iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0);
                    if GetAsyncKeyState(k.vkCode as i32) >= 0 {
                        ALONE.set(!other);
                    }
                } else if win {
                    if ALONE.replace(false) {
                        tap();
                        let _ = PostMessageW(Some(HWND(TO.load(SeqCst) as _)), PRESSED, WPARAM(0), LPARAM(0));
                    }
                } else if down {
                    ALONE.set(false);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
pub fn set(on: bool, to: HWND) {
    TO.store(to.0 as isize, SeqCst);
    // 1は「準備中」。2つ動いてしまわないように、先に席を取る
    let t = THREAD.load(SeqCst);
    if on && t == 0 && THREAD.compare_exchange(0, 1, SeqCst, SeqCst).is_ok() {
        std::thread::spawn(|| unsafe {
            THREAD.store(GetCurrentThreadId(), SeqCst);
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {}
            if let Ok(h) = h {
                let _ = UnhookWindowsHookEx(h);
            }
            THREAD.store(0, SeqCst);
        });
    } else if !on && t > 1 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
