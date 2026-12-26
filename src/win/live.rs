//! 後ろの窓が透けて見えるガラス。ぼかすのはWindows自身（CreateHostBackdropBrush と DWMWA_USE_HOSTBACKDROPBRUSH）。
//! なぎさは「ここを透かして」と頼むだけで、画面を写し取ったり、窓の中身を読んだりしない。
//! 島やカードと同じ形の窓を、バーの窓のすぐ下に1枚ずつ敷く。
use super::conf;
use crate::paint::Box4;
use windows::core::{s, w, Interface, BOOL, HRESULT, PCWSTR};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const CLASS: PCWSTR = w!("NagisaGlass");

/// 前に出した窓を、クリックがすり抜けるようにする。下のバーの窓が受け取る
pub unsafe extern "system" fn quiet(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

pub struct Live {
    compositor: Compositor,
    brush: CompositionBackdropBrush,
    _queue: DispatcherQueueController,
}
/// 途中で落ちたときに、次は使わないようにするための目印
fn mark() -> std::path::PathBuf {
    conf::dir().join("glass-try")
}
/// しばらく無事に動いた。目印を消す
pub fn fine() {
    let _ = std::fs::remove_file(mark());
}
fn allowed() -> bool {
    let mut v = 1u32;
    let mut n = 4u32;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n));
    }
    v != 0
}
impl Live {
    pub fn new() -> Option<Live> {
        if mark().exists() {
            conf::log("窓を透かすガラス: 前回の途中で終わっていたので、今回は使いません");
            fine();
            return None;
        }
        if !allowed() {
            conf::log("窓を透かすガラス: Windowsの「透明効果」がオフなので使いません");
            return None;
        }
        let _ = std::fs::write(mark(), "1");
        match unsafe { Live::make() } {
            Ok(l) => {
                conf::log("窓を透かすガラス: 使えます");
                Some(l)
            }
            Err(e) => {
                conf::log(&format!("窓を透かすガラス: 使えません（{e}）"));
                fine();
                None
            }
        }
    }
    unsafe fn make() -> windows::core::Result<Live> {
        unsafe {
            // 古いWindowsでもなぎさ自体は起動できるように、あるかどうかを確かめてから呼ぶ
            type Create = unsafe extern "system" fn(DispatcherQueueOptions, *mut *mut core::ffi::c_void) -> HRESULT;
            let lib = LoadLibraryExW(w!("coremessaging.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            let f = GetProcAddress(lib, s!("CreateDispatcherQueueController")).ok_or_else(windows::core::Error::from_thread)?;
            let f: Create = std::mem::transmute(f);
            let mut p = std::ptr::null_mut();
            f(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE }, &mut p).ok()?;
            if p.is_null() {
                return Err(E_POINTER.into());
            }
            let queue = DispatcherQueueController::from_raw(p);
            let compositor = Compositor::new()?;
            let brush = compositor.CreateHostBackdropBrush()?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: CLASS, ..Default::default() });
            Ok(Live { compositor, brush, _queue: queue })
        }
    }
}

struct Sheet {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    sprite: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    at: (i32, i32, i32, i32),
    round: f32,
    alpha: f32,
    shown: bool,
}
impl Sheet {
    fn new(l: &Live) -> windows::core::Result<Sheet> {
        unsafe {
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let make = || -> windows::core::Result<_> {
                let on = BOOL(1);
                DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)?;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
                let target = l.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
                let sprite = l.compositor.CreateSpriteVisual()?;
                sprite.SetBrush(&l.brush)?;
                let shape = l.compositor.CreateRoundedRectangleGeometry()?;
                sprite.SetClip(&l.compositor.CreateGeometricClipWithGeometry(&shape)?)?;
                target.SetRoot(&sprite)?;
                Ok((target, sprite, shape))
            };
            match make() {
                Ok((target, sprite, shape)) => Ok(Sheet { hwnd, _target: target, sprite, shape, at: Default::default(), round: 0.0, alpha: -1.0, shown: false }),
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    Err(e)
                }
            }
        }
    }
    fn set(&mut self, at: (i32, i32, i32, i32), round: f32, alpha: f32, under: HWND) -> windows::core::Result<()> {
        if (at.2, at.3) != (self.at.2, self.at.3) || round != self.round {
            let size = Vector2 { X: at.2 as f32, Y: at.3 as f32 };
            self.sprite.SetSize(size)?;
            // 縁から色がはみ出して見えないように、半ピクセルだけ小さく
            self.shape.SetOffset(Vector2 { X: 0.5, Y: 0.5 })?;
            self.shape.SetSize(Vector2 { X: size.X - 1.0, Y: size.Y - 1.0 })?;
            let r = (round - 0.5).max(0.0);
            self.shape.SetCornerRadius(Vector2 { X: r, Y: r })?;
            self.round = round;
        }
        if alpha != self.alpha {
            self.sprite.SetOpacity(alpha)?;
            self.alpha = alpha;
        }
        if at != self.at || !self.shown {
            unsafe { SetWindowPos(self.hwnd, Some(under), at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW)? };
            (self.at, self.shown) = (at, true);
        }
        Ok(())
    }
    fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// バーの窓1枚分の、敷いてあるガラス
#[derive(Default)]
pub struct Sheets(Vec<Sheet>);
impl Sheets {
    /// `shapes` は窓の中での場所と、角の丸み、濃さ
    pub fn lay(&mut self, l: &Live, shapes: &[(Box4, f32, f32)], origin: (i32, i32), under: HWND) -> windows::core::Result<()> {
        for (i, (r, round, alpha)) in shapes.iter().enumerate() {
            if i >= self.0.len() {
                self.0.push(Sheet::new(l)?);
            }
            self.0[i].set((origin.0 + r.x as i32, origin.1 + r.y as i32, r.w as i32, r.h as i32), *round, *alpha, under)?;
        }
        self.0.iter_mut().skip(shapes.len()).for_each(Sheet::hide);
        Ok(())
    }
    pub fn hide(&mut self) {
        self.0.iter_mut().for_each(Sheet::hide);
    }
    pub fn raise(&self, under: HWND) {
        for s in self.0.iter().filter(|s| s.shown) {
            unsafe {
                let _ = SetWindowPos(s.hwnd, Some(under), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
    }
}
