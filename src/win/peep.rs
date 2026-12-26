//! 窓のプレビュー。縮めて映すのはWindows自身（DWMのサムネイル）で、動いている窓は動いたまま映る。
//! なぎさは場所を決めるだけで、窓の中身は受け取らない。
use crate::paint::Box4;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("NagisaPeep");

struct One {
    hwnd: HWND,
    thumb: isize,
    from: isize,
    at: (i32, i32, i32, i32),
}
impl One {
    fn new(from: isize) -> Option<One> {
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None).ok()?;
            let Ok(thumb) = DwmRegisterThumbnail(hwnd, HWND(from as _)) else {
                let _ = DestroyWindow(hwnd);
                return None;
            };
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE as *const _ as _, 4);
            Some(One { hwnd, thumb, from, at: Default::default() })
        }
    }
    /// 形を変えずに、枠の中にいっぱいに映す
    fn set(&mut self, r: (f32, f32, f32, f32)) {
        unsafe {
            let Ok(s) = DwmQueryThumbnailSourceSize(self.thumb) else { return };
            if s.cx <= 0 || s.cy <= 0 {
                return;
            }
            let k = (r.2 / s.cx as f32).min(r.3 / s.cy as f32);
            let (w, h) = ((s.cx as f32 * k).round().max(8.0), (s.cy as f32 * k).round().max(8.0));
            let at = ((r.0 + (r.2 - w) / 2.0).round() as i32, (r.1 + (r.3 - h) / 2.0).round() as i32, w as i32, h as i32);
            if at == self.at {
                return;
            }
            self.at = at;
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: 0, top: 0, right: at.2, bottom: at.3 },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(self.thumb, &p);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}
impl Drop for One {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.thumb);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[derive(Default)]
pub struct Peep {
    all: Vec<One>,
    /// 映せなかった窓。何度も頼まない
    bad: Vec<isize>,
}
impl Peep {
    pub fn class() {
        unsafe {
            let inst = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(super::live::quiet), hInstance: inst, lpszClassName: CLASS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
        }
    }
    /// 窓と、映す場所（バーの窓の中のピクセル）。空なら全部しまう
    pub fn show(&mut self, want: &[(isize, Box4)], origin: (i32, i32)) {
        if want.is_empty() {
            self.bad.clear();
        }
        self.all.retain(|o| want.iter().any(|w| w.0 == o.from));
        for (h, r) in want.iter().filter(|w| !self.bad.contains(&w.0)).cloned().collect::<Vec<_>>() {
            if !self.all.iter().any(|o| o.from == h) {
                match One::new(h) {
                    Some(o) => self.all.push(o),
                    None => self.bad.push(h),
                }
            }
            if let Some(o) = self.all.iter_mut().find(|o| o.from == h) {
                o.set((origin.0 as f32 + r.x, origin.1 as f32 + r.y, r.w, r.h));
            }
        }
    }
}
