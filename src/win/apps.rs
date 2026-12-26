//! 開いている窓とアプリ、そのアイコン。
use super::conf::Pin;
use crate::paint::Art;
use std::collections::HashMap;
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
#[derive(Clone)]
pub struct Window {
    pub hwnd: isize,
    pub title: String,
}
/// スレッドの間で渡せる、まだ絵にしていないアイコン
#[derive(Clone)]
pub struct Raw(pub u32, pub u32, pub Vec<u8>);
#[derive(Clone)]
pub struct Info {
    pub id: String,
    pub launch: String,
    pub name: String,
    pub windows: Vec<Window>,
    /// 初めて見せるときだけ入っている
    pub icon: Option<Raw>,
}

/// 画面1枚の様子
#[derive(Clone, PartialEq, Debug)]
pub struct Desk {
    pub mon: (i32, i32, i32, i32),
    /// 一番手前の窓が、画面いっぱい（ゲームや動画）
    pub full: bool,
    /// 最大化された窓がある
    pub zoomed: bool,
    /// バーの後ろに、窓が入り込んでいる
    pub low: bool,
    /// その窓の下端の色
    pub colour: Option<(u8, u8, u8)>,
}

/// 同じアプリなのに、ピン留めと窓でexeが違うものをそろえる。
/// - Discordなど: ピンは `…\\Discord\\Update.exe`、窓は `…\\Discord\\app-1.2.3\\Discord.exe`
/// - Steam: ピンは `…\\Steam\\steam.exe`、窓は `…\\Steam\\bin\\…\\steamwebhelper.exe`
pub fn same_app(low: &str) -> String {
    let p: Vec<&str> = low.split('\\').collect();
    let n = p.len();
    if n > 2 && p[n - 2].strip_prefix("app-").is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) {
        return format!("{}\\update.exe", p[..n - 2].join("\\"));
    }
    if p[n - 1] == "steamwebhelper.exe" {
        if let Some(i) = p.iter().position(|d| *d == "bin") {
            return format!("{}\\steam.exe", p[..i].join("\\"));
        }
    }
    low.into()
}

struct Known {
    launch: String,
    name: String,
    icon: Option<Raw>,
    sent: bool,
}
#[derive(Default)]
pub struct Finder {
    known: HashMap<String, Known>,
    /// 窓ごとの持ち主。毎回調べ直さない
    owner: HashMap<isize, (u32, String)>,
    order: Vec<String>,
    /// 前に見た最大化の窓と、色を調べた時刻
    seen: HashMap<(i32, i32, i32, i32), (isize, std::time::Instant, Option<(u8, u8, u8)>)>,
    /// 最大化の様子が変わった時刻
    pub turned: Option<std::time::Instant>,
}

unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}
/// Alt+Tabに出てくるような窓か
fn counts(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let app = ex & WS_EX_APPWINDOW.0 != 0;
        if !app && (ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c) as usize;
        cloaked == 0 && GetWindowTextLengthW(h) > 0 && !matches!(String::from_utf16_lossy(&c[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow")
    }
}
type PackageOf = unsafe extern "system" fn(HANDLE, *mut u32, *mut u16) -> i32;
/// なくても落ちないように、あるかどうかを確かめてから使う
fn package_of() -> Option<PackageOf> {
    unsafe {
        let k = GetModuleHandleW(windows::core::w!("kernel32.dll")).ok()?;
        GetProcAddress(k, windows::core::s!("GetApplicationUserModelId")).map(|f| std::mem::transmute::<_, PackageOf>(f))
    }
}
fn process(pid: u32) -> (String, Option<String>) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Default::default() };
        let mut b = [0u16; 1024];
        let mut n = 1024;
        let path = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).map(|_| text(&b)).unwrap_or_default();
        let mut b = [0u16; 256];
        let mut n = 256;
        let pack = package_of().filter(|f| f(p, &mut n, b.as_mut_ptr()) == 0).map(|_| text(&b));
        let _ = CloseHandle(p);
        (path, pack.filter(|s| !s.is_empty()))
    }
}
/// 入っているのが文字なら取り出す
pub fn words(v: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT) -> Option<String> {
    unsafe {
        let i = &v.Anonymous.Anonymous;
        if i.vt != windows::Win32::System::Variant::VT_LPWSTR || i.Anonymous.pwszVal.is_null() {
            return None;
        }
        i.Anonymous.pwszVal.to_string().ok().filter(|s| !s.is_empty())
    }
}
fn window_app(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        words(&s.GetValue(&PKEY_AppUserModel_ID).ok()?)
    }
}
/// 表示に使う名前。exeの説明から取る
fn described(path: &str) -> Option<String> {
    unsafe {
        let p = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, windows::core::w!("\\VarFileInfo\\Translation"), &mut at, &mut len).as_bool() || len < 4 {
            return None;
        }
        let (l, c) = (*(at as *const u16), *(at as *const u16).add(1));
        let key = HSTRING::from(format!("\\StringFileInfo\\{l:04x}{c:04x}\\FileDescription"));
        if !VerQueryValueW(b.as_ptr() as _, &key, &mut at, &mut len).as_bool() || len == 0 {
            return None;
        }
        let s = text(std::slice::from_raw_parts(at as *const u16, len as usize)).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}
fn item(path: &str) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None).ok() }
}
fn item_name(i: &IShellItem) -> Option<String> {
    unsafe {
        let p = i.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
fn picture(i: &IShellItem) -> Option<Raw> {
    unsafe {
        let f: IShellItemImageFactory = i.cast().ok()?;
        // 大きい絵を持っていない古いアプリでは、Windowsが「枠の真ん中に小さい絵」を返してくる。
        // その場合は、枠が付かない大きさまで下げて頼み直す
        for n in [96, 48, 32, 16] {
            let Ok(bmp) = f.GetImage(SIZE { cx: n, cy: n }, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT) else { continue };
            let r = pixels(bmp);
            let _ = DeleteObject(bmp.into());
            if let Some(r) = r {
                if n == 16 || !r.framed() {
                    return Some(r.trimmed());
                }
            }
        }
        None
    }
}
fn pixels(bmp: HBITMAP) -> Option<Raw> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 || b.bmWidth <= 0 || b.bmHeight <= 0 || b.bmWidth > 512 || b.bmHeight > 512 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight);
        let mut v = vec![0u8; (w * h * 4) as usize];
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(v.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        if v.iter().all(|b| *b == 0) {
            return None;
        }
        // 透明の情報がない古いアイコンは、全部を不透明とみなす
        let solid = v.chunks_exact(4).all(|p| p[3] == 0);
        for p in v.chunks_exact_mut(4) {
            p.swap(0, 2);
            if solid {
                p[3] = 255;
            } else if p[3] > 0 {
                // Windowsは透明度を掛けた色で返すので、元に戻す
                let a = p[3] as u32;
                (0..3).for_each(|k| p[k] = (p[k] as u32 * 255 / a).min(255) as u8);
            }
        }
        Some(Raw(w as u32, h as u32, v))
    }
}
/// 上の方法で取れなかったときの、昔ながらの取り方
fn old_icon(path: &str) -> Option<Raw> {
    unsafe {
        let mut i = HICON::default();
        if SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut i), None, 96).is_err() || i.is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let r = GetIconInfo(i, &mut info).ok().and_then(|_| pixels(info.hbmColor));
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DestroyIcon(i);
        r
    }
}
impl Raw {
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.0 + x) * 4) as usize;
        [self.2[i], self.2[i + 1], self.2[i + 2], self.2[i + 3]]
    }
    /// 一番外側だけに細い線があって、そのすぐ内側が空いている
    pub fn framed(&self) -> bool {
        let (w, h) = (self.0, self.1);
        if w < 24 || h < 24 {
            return false;
        }
        let ring = |d: u32| (d..w - d).flat_map(move |x| [(x, d), (x, h - 1 - d)]).chain((d..h - d).flat_map(move |y| [(d, y), (w - 1 - d, y)]));
        let seen = |d: u32| {
            let (n, all) = ring(d).fold((0, 0), |(n, all), (x, y)| (n + (self.px(x, y)[3] > 8) as u32, all + 1));
            n as f32 / all as f32
        };
        (0..3).any(|d| seen(d) > 0.85) && seen(5) < 0.05 && seen(8) < 0.05
    }
    /// 小さい絵が広い余白の中にあるときは、余白を落とす
    pub fn trimmed(self) -> Raw {
        let (w, h) = (self.0, self.1);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if self.px(x, y)[3] > 16 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return self;
        }
        let side = (x1 - x0).max(y1 - y0);
        // ふつうのアイコンの余白はそのまま。半分より小さいときだけ
        if side * 100 > w.min(h) * 55 || side < 8 {
            return self;
        }
        let (ox, oy) = ((x0 + x1).saturating_sub(side) / 2, (y0 + y1).saturating_sub(side) / 2);
        let (ox, oy) = (ox.min(w - side), oy.min(h - side));
        let v = (0..side * side).flat_map(|i| self.px(ox + i % side, oy + i / side)).collect();
        Raw(side, side, v)
    }
    pub fn art(&self) -> Option<Art> {
        Art::new(self.0, self.1, &self.2)
    }
}

/// 今タスクバーにピン留めされているものを写す。元のピン留めは変えない。
pub fn import() -> Vec<Pin> {
    let win = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    let explorer = format!("{win}\\explorer.exe");
    let mut v = vec![Pin { id: explorer.to_lowercase(), launch: explorer.clone(), name: "エクスプローラー".into() }];
    let d = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut files: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect();
    files.sort();
    for f in files {
        let Some(t) = target(&f.to_string_lossy()).filter(|t| t.to_lowercase().ends_with(".exe")) else { continue };
        let id = same_app(&t.to_lowercase());
        if !v.iter().any(|p| p.id == id) {
            v.push(Pin { id, launch: f.to_string_lossy().into(), name: f.file_stem().unwrap_or_default().to_string_lossy().into() });
        }
    }
    v
}
fn target(lnk: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        Some(text(&b)).filter(|s| !s.is_empty())
    }
}

impl Finder {
    /// 変わってから1.5秒の間
    pub fn fresh(&self) -> bool {
        self.turned.is_some_and(|t| t.elapsed().as_millis() < 1500)
    }
    fn learn(&mut self, id: &str, launch: &str, name: Option<&str>, real: &str) {
        if self.known.contains_key(id) {
            return;
        }
        // パッケージ版のアプリは「!」の入った名前で呼ばれる
        let place = if id.contains('!') && !id.contains('\\') { format!("shell:AppsFolder\\{id}") } else { real.to_string() };
        let i = item(&place);
        let stem = || std::path::Path::new(real).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let own = if place == real { described(real) } else { i.as_ref().and_then(item_name) };
        self.known.insert(id.into(), Known {
            launch: if launch.is_empty() { place } else { launch.into() },
            name: name.map(Into::into).or(own).unwrap_or_else(stem),
            icon: i.as_ref().and_then(picture).or_else(|| old_icon(real)),
            sent: false,
        });
    }
    pub fn look(&mut self, pins: &[Pin]) -> (Vec<Info>, Vec<Desk>) {
        let mut all: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        }
        all.retain(|h| counts(*h));
        let desks = self.desks(&all);
        self.owner.retain(|h, _| all.iter().any(|a| a.0 as isize == *h));
        let mut windows: HashMap<String, Vec<Window>> = HashMap::new();
        for h in all {
            let key = h.0 as isize;
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            let mut real = String::new();
            let mut id = match self.owner.get(&key) {
                Some((p, id)) if *p == pid => id.clone(),
                _ => {
                    let (path, pack) = process(pid);
                    let low = path.to_lowercase();
                    let id = if low.ends_with("\\applicationframehost.exe") { window_app(h).unwrap_or(low) } else { pack.unwrap_or_else(|| same_app(&low)) };
                    real = path;
                    self.owner.insert(key, (pid, id.clone()));
                    id
                }
            };
            if id.is_empty() {
                continue;
            }
            if !real.is_empty() {
                if !pins.iter().any(|p| p.id == id) {
                    // 場所が違っても、名前が同じならピンと同じアプリとみなす（Discordの新旧の置き場所など）
                    let n = if id.contains('!') { item(&format!("shell:AppsFolder\\{id}")).as_ref().and_then(item_name) } else { described(&real) };
                    if let Some(p) = n.and_then(|n| pins.iter().find(|p| p.name.eq_ignore_ascii_case(&n))) {
                        self.owner.insert(key, (pid, p.id.clone()));
                        id = p.id.clone();
                    }
                }
                // ピン留めしてあるアプリは、ピンの名前と開き方を使う
                let pin = pins.iter().find(|p| p.id == id);
                let real = if id.contains('!') && !id.contains('\\') { id.clone() } else { real };
                self.learn(&id, pin.map_or("", |p| &p.launch), pin.map(|p| p.name.as_str()), &real);
            }
            if !self.known.contains_key(&id) {
                continue;
            }
            // 固まっている窓に聞いても待たされない聞き方
            let mut b = [0u16; 256];
            let n = unsafe { InternalGetWindowText(h, &mut b) } as usize;
            windows.entry(id).or_default().push(Window { hwnd: key, title: String::from_utf16_lossy(&b[..n.min(256)]) });
        }
        // 開いた順に並べる。窓の重なりが変わっても、アイコンの場所は動かない
        self.order.retain(|i| windows.contains_key(i));
        let mut new: Vec<_> = windows.keys().filter(|i| !self.order.contains(i)).cloned().collect();
        new.sort();
        self.order.extend(new);
        for p in pins {
            self.learn(&p.id, &p.launch, Some(&p.name), &p.id);
        }
        let ids: Vec<String> = pins.iter().map(|p| p.id.clone()).chain(self.order.iter().filter(|i| !pins.iter().any(|p| p.id == **i)).cloned()).collect();
        let infos = ids.into_iter().map(|id| {
            let k = self.known.get_mut(&id).unwrap();
            let icon = if std::mem::replace(&mut k.sent, true) { None } else { k.icon.take() };
            let mut w = windows.remove(&id).unwrap_or_default();
            w.sort_by_key(|w| w.hwnd);
            Info { launch: k.launch.clone(), name: k.name.clone(), windows: w, icon, id }
        }).collect();
        (infos, desks)
    }

    /// 手前から順に並んだ窓を見て、画面ごとの様子をまとめる。
    fn desks(&mut self, all: &[HWND]) -> Vec<Desk> {
        super::monitors().iter().map(|m| {
            let r = m.mon;
            let mon = (r.left, r.top, r.right, r.bottom);
            let (mut first, mut full, mut big) = (true, false, None);
            for h in all {
                unsafe {
                    if IsIconic(*h).as_bool() || MonitorFromWindow(*h, MONITOR_DEFAULTTONULL) != m.handle {
                        continue;
                    }
                    if std::mem::take(&mut first) {
                        full = covers(*h, &r);
                    }
                    if IsZoomed(*h).as_bool() {
                        big = Some(h.0 as isize);
                        break;
                    }
                }
            }
            let colour = big.and_then(|h| {
                let old = self.seen.get(&mon).copied();
                match old {
                    // 窓が変わった直後は、開く動きの途中の色を拾うことがあるので、何度も見直す
                    Some((w, t, c)) if w == h && !self.fresh() && t.elapsed().as_millis() < 900 => c,
                    _ => {
                        if old.is_none_or(|o| o.0 != h) {
                            self.turned = Some(std::time::Instant::now());
                        }
                        let c = edge_colour(&r, m.work.bottom).or(old.and_then(|o| o.2));
                        self.seen.insert(mon, (h, std::time::Instant::now(), c));
                        c
                    }
                }
            });
            // 場所が空けてあれば、最大化した窓はバーの後ろまで来ない
            let room = r.bottom - m.work.bottom >= 24;
            let top = if room { m.work.bottom } else { r.bottom - (48.0 * m.scale) as i32 };
            let low = all.iter().any(|h| unsafe {
                let mut q = RECT::default();
                !IsIconic(*h).as_bool() && !(room && IsZoomed(*h).as_bool())
                    && DwmGetWindowAttribute(*h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_ok()
                    && q.bottom > top + 2 && q.top < r.bottom && q.right > r.left && q.left < r.right
            });
            Desk { mon, full, zoomed: big.is_some(), low, colour }
        }).collect()
    }
}

/// 枠のない窓が、画面を全部おおっているか
pub fn covers(h: HWND, m: &RECT) -> bool {
    unsafe {
        let mut r = RECT::default();
        let framed = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        !framed && GetWindowRect(h, &mut r).is_ok() && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}
/// バーのすぐ上の1行だけを見て、左右の端のほうの真ん中あたりの色を選ぶ。絵は残さない。
fn edge_colour(m: &RECT, bottom: i32) -> Option<(u8, u8, u8)> {
    let w = m.right - m.left;
    if bottom >= m.bottom || w < 100 {
        return None;
    }
    unsafe {
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -1, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let from = GetDC(None);
        let dc = CreateCompatibleDC(Some(from));
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(b) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, b.into());
            if BitBlt(dc, 0, 0, w, 1, Some(from), m.left, bottom - 4, SRCCOPY).is_ok() && !bits.is_null() {
                let _ = GdiFlush();
                let row = std::slice::from_raw_parts(bits as *const [u8; 4], w as usize);
                let mut v: Vec<[u8; 4]> = (0..24).map(|i| row[(w as usize - 1) * if i < 12 { 1 + i } else { 76 + i } / 100]).collect();
                v.sort_by_key(|c| c[0] as u32 + c[1] as u32 * 2 + c[2] as u32);
                let c = v[12];
                out = Some((c[2], c[1], c[0]));
            }
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, from);
        out
    }
}
/// スタートメニューに置く
pub fn shortcut() {
    unsafe {
        let Some(d) = std::env::var_os("APPDATA") else { return };
        let to = std::path::PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs\なぎさ.lnk");
        let me = std::env::current_exe().unwrap_or_default();
        if let Ok(l) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) {
            let _ = l.SetPath(&HSTRING::from(me.as_os_str()));
            if let Ok(f) = l.cast::<IPersistFile>() {
                let _ = f.Save(&HSTRING::from(to.as_os_str()), true);
            }
        }
    }
}

/// スタートメニューに出るアプリ全部。id は「shell:AppsFolder\\」のあとに続く名前か、.lnk の場所
pub fn installed() -> Vec<(String, String)> {
    let mut v = vec![];
    unsafe {
        if let Some(e) = item("shell:AppsFolder").and_then(|f| f.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems).ok()) {
            let mut one = [None];
            let mut n = 0;
            while e.Next(&mut one, Some(&mut n)).is_ok() && n == 1 {
                let Some(i) = one[0].take() else { break };
                let id = i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().and_then(|p| {
                    let s = p.to_string().ok();
                    CoTaskMemFree(Some(p.0 as _));
                    s
                });
                if let (Some(id), Some(name)) = (id, item_name(&i)) {
                    v.push((format!("shell:AppsFolder\\{id}"), name));
                }
                if v.len() > 3000 {
                    break;
                }
            }
        }
    }
    if v.is_empty() {
        // 一覧がもらえないときは、スタートメニューのフォルダーを自分で見る
        for d in ["APPDATA", "ProgramData"] {
            let Some(d) = std::env::var_os(d) else { continue };
            let mut todo = vec![std::path::PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs")];
            while let Some(d) = todo.pop() {
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        todo.push(p);
                    } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                        v.push((p.to_string_lossy().into(), p.file_stem().unwrap_or_default().to_string_lossy().into()));
                    }
                }
            }
        }
    }
    v.sort_by_cached_key(|(_, n)| norm(n));
    v.dedup();
    v
}
pub fn icon_of(id: &str) -> Option<Raw> {
    item(id).as_ref().and_then(picture).or_else(|| old_icon(id))
}
/// 探すときの形。大文字小文字、全角半角、ひらがなカタカナの違いをなくす
pub fn norm(s: &str) -> String {
    s.chars().flat_map(|c| {
        let c = match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            c => c,
        };
        c.to_lowercase()
    }).collect()
}
/// exeの名前とアイコン。音量の一覧で使う
pub fn about(pid: u32) -> Option<(String, String, Option<Raw>)> {
    let (path, _) = process(pid);
    if path.is_empty() {
        return None;
    }
    let name = described(&path).unwrap_or_else(|| std::path::Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into());
    let icon = item(&path).as_ref().and_then(picture).or_else(|| old_icon(&path));
    Some((path.to_lowercase(), name, icon))
}
/// 名前だけ速く知りたいとき
pub fn path_of(pid: u32) -> String {
    process(pid).0.to_lowercase()
}

/// 窓を前に出す。もう前にあれば、しまう。
pub fn toggle(h: isize, front: bool) {
    unsafe {
        let w = HWND(h as _);
        if front && !IsIconic(w).as_bool() {
            let _ = ShowWindowAsync(w, SW_MINIMIZE);
            return;
        }
        // 前に出てよい順番は、今クリックを受けた自分にある。待つのは別のスレッドで
        super::winkey::tap();
        if !IsIconic(w).as_bool() {
            if !SetForegroundWindow(w).as_bool() {
                SwitchToThisWindow(w, true);
            }
            return;
        }
        // しまう前が最大化なら、最大化で戻す。命令は1回だけ。2回送ると、最大化が解けてしまう
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let big = GetWindowPlacement(w, &mut p).is_ok() && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        let _ = ShowWindowAsync(w, if big { SW_SHOWMAXIMIZED } else { SW_RESTORE });
    }
    std::thread::spawn(move || unsafe {
        let w = HWND(h as _);
        for _ in 0..40 {
            if !IsIconic(w).as_bool() {
                if GetForegroundWindow() != w {
                    let _ = SetForegroundWindow(w);
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        // 管理者として動いているアプリには、上の頼み方が届かない
        SwitchToThisWindow(w, true);
    });
}
pub fn open(what: &str) {
    let what = what.to_string();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, PCWSTR::null(), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    });
}
