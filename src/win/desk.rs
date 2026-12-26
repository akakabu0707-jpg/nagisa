//! デスクトップ。アイコンの番人と、背景。
//! ファイルには触らない。変えるのは、アイコンの表示される場所と、壁紙の設定だけ。
use super::conf;
use super::feeds::News;
use super::monitors;
use crate::glass::{Back, Fit};
use crate::keep::{Act, Keeper, Spot};
use crate::sea::{self, Hour};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;

pub enum Ask {
    /// 画面が変わった、スリープから戻った
    Stir,
    /// 番をするかどうか
    Watch(bool),
    Remember,
    PutBack,
    Paint(Hour),
    Unpaint,
    /// ガラスの質感を使うかどうか
    Glass(bool),
}

/// デスクトップのアイコンが並んでいる場所。毎回取り直すので、エクスプローラーが起動し直しても平気。
fn view() -> windows::core::Result<IFolderView2> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let place = VARIANT::from(CSIDL_DESKTOP as i32);
        let d = all.FindWindowSW(&place, &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let s: IServiceProvider = d.cast()?;
        let b: IShellBrowser = s.QueryService(&SID_STopLevelBrowser)?;
        b.QueryActiveShellView()?.cast()
    }
}
struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as _)) }
    }
}
/// 1つずつ。名前は、同じ名前が2つあっても区別できる長い形
fn icons(v: &IFolderView2) -> windows::core::Result<Vec<(Spot, Pidl)>> {
    unsafe {
        let folder: IShellFolder = v.GetFolder()?;
        let e: IEnumIDList = v.Items(SVGIO_ALLVIEW)?;
        let mut out = vec![];
        loop {
            let mut one = [std::ptr::null_mut()];
            let mut n = 0;
            if e.Next(&mut one, Some(&mut n)).is_err() || n == 0 || one[0].is_null() || out.len() > 5000 {
                break;
            }
            let id = Pidl(one[0]);
            let mut name = STRRET::default();
            if folder.GetDisplayNameOf(id.0, SHGDN_FORPARSING, &mut name).is_err() {
                continue;
            }
            let mut b = [0u16; 1024];
            if StrRetToBufW(&mut name, Some(id.0), &mut b).is_err() {
                continue;
            }
            let p = v.GetItemPosition(id.0)?;
            out.push(((super::apps::text(&b), p.x, p.y), id));
        }
        Ok(out)
    }
}
fn read() -> Vec<Spot> {
    view().and_then(|v| icons(&v)).map(|v| v.into_iter().map(|x| x.0).collect()).unwrap_or_default()
}
/// 動かした数を返す。自動整列が入っていると、Windowsが場所を決めるので動かせない
fn put(to: &[Spot]) -> Result<usize, String> {
    let v = view().map_err(|e| e.to_string())?;
    unsafe {
        if v.GetCurrentFolderFlags().is_ok_and(|f| f & FWF_AUTOARRANGE.0 as u32 != 0) {
            return Err("自動整列".into());
        }
        let all = icons(&v).map_err(|e| e.to_string())?;
        let mut n = 0;
        // 1回目で場所がふさがっていて、ずれることがあるので2周する
        for _ in 0..2 {
            for t in to {
                if let Some((_, id)) = all.iter().find(|a| a.0 .0 == t.0) {
                    let id = id.0 as *const ITEMIDLIST;
                    let p = POINT { x: t.1, y: t.2 };
                    n += v.SelectAndPositionItems(1, &id, Some(&p), SVSI_POSITIONITEM.0 as u32).is_ok() as usize;
                }
            }
        }
        Ok(n / 2)
    }
}

/// 画面の組み合わせの呼び名と、全体の左上
fn layout() -> (String, (i32, i32), Option<(i32, i32, i32, i32)>) {
    let m = monitors();
    let mut v: Vec<String> = m.iter().map(|m| format!("{},{},{},{},{}", m.mon.left, m.mon.top, m.mon.right, m.mon.bottom, (m.scale * 100.0) as i32)).collect();
    v.sort();
    let at = (m.iter().map(|m| m.mon.left).min().unwrap_or(0), m.iter().map(|m| m.mon.top).min().unwrap_or(0));
    (v.join(";"), at, m.first().map(|m| (m.mon.left, m.mon.top, m.mon.right, m.mon.bottom)))
}

fn file() -> std::path::PathBuf {
    conf::dir().join("icons.txt")
}
fn load() -> Vec<(String, Vec<Spot>)> {
    let mut v: Vec<(String, Vec<Spot>)> = vec![];
    for l in std::fs::read_to_string(file()).unwrap_or_default().lines() {
        if let Some(k) = l.strip_prefix('@') {
            v.push((k.into(), vec![]));
        } else if let (Some(last), [x, y, name]) = (v.last_mut(), &l.splitn(3, '\t').collect::<Vec<_>>()[..]) {
            if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                last.1.push((name.to_string(), x, y));
            }
        }
    }
    v
}
fn save(k: &Keeper) {
    let s: String = k.saved.iter().map(|(k, v)| format!("@{k}\n") + &v.iter().map(|(n, x, y)| format!("{x}\t{y}\t{n}\n")).collect::<String>()).collect();
    let new = conf::dir().join("icons.new");
    if std::fs::write(&new, s).is_ok() {
        let _ = std::fs::copy(file(), conf::dir().join("icons-old.txt"));
        let _ = std::fs::rename(new, file());
    }
}

// ---- 背景 ----

fn papers() -> windows::core::Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}
fn string(p: windows::core::PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
fn before() -> std::path::PathBuf {
    conf::dir().join("wall-before.txt")
}
/// 今の壁紙を書き残す。なぎさの背景に変えたあとは、上書きしない
fn note_before(w: &IDesktopWallpaper) {
    if before().exists() {
        return;
    }
    unsafe {
        let mut s = format!("position\t{}\n", w.GetPosition().map_or(DWPOS_FILL.0, |p| p.0));
        for i in 0..w.GetMonitorDevicePathCount().unwrap_or(0) {
            if let Ok(id) = w.GetMonitorDevicePathAt(i).map(string) {
                let p = w.GetWallpaper(&HSTRING::from(&id)).map(string).unwrap_or_default();
                s += &format!("{id}\t{p}\n");
            }
        }
        let _ = std::fs::write(before(), s);
    }
}
fn paint(h: Hour) -> Result<usize, String> {
    let e = |e: windows::core::Error| e.to_string();
    let w = papers().map_err(e)?;
    note_before(&w);
    let tall = monitors().first().map_or(1080, |m| m.mon.bottom - m.mon.top) as f32;
    let name = Hour::ALL.iter().find(|x| x.0 == h).map_or("night", |x| x.1);
    let mut n = 0;
    unsafe {
        for i in 0..w.GetMonitorDevicePathCount().map_err(e)? {
            let Ok(id) = w.GetMonitorDevicePathAt(i).map(string) else { continue };
            let id = HSTRING::from(id);
            // 今つながっていない画面には、大きさがない
            let Ok(r) = w.GetMonitorRECT(&id) else { continue };
            let (ww, hh) = (r.right - r.left, r.bottom - r.top);
            if !(200..=8000).contains(&ww) || !(200..=8000).contains(&hh) {
                continue;
            }
            let p = conf::dir().join(format!("wall-arc-{name}-{ww}x{hh}-{}-{}.jpg", r.left, r.top));
            if !p.exists() {
                let v = sea::paint(h, (r.left, r.top), (ww as u32, hh as u32), tall);
                let mut b = vec![];
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, 96).encode(&v, ww as u32, hh as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
                std::fs::write(&p, b).map_err(|e| e.to_string())?;
            }
            w.SetWallpaper(&id, &HSTRING::from(p.as_os_str())).map_err(e)?;
            n += 1;
        }
        let _ = w.SetPosition(DWPOS_FILL);
    }
    Ok(n)
}
fn unpaint() -> Result<usize, String> {
    let s = std::fs::read_to_string(before()).map_err(|_| "前の背景の記録がありません".to_string())?;
    let w = papers().map_err(|e| e.to_string())?;
    let mut n = 0;
    unsafe {
        for l in s.lines() {
            match l.split_once('\t') {
                Some(("position", p)) => {
                    let _ = w.SetPosition(DESKTOP_WALLPAPER_POSITION(p.parse().unwrap_or(DWPOS_FILL.0)));
                }
                Some((id, p)) => n += w.SetWallpaper(&HSTRING::from(id), &HSTRING::from(p)).is_ok() as usize,
                None => {}
            }
        }
    }
    if n > 0 {
        let _ = std::fs::remove_file(before());
        return Ok(n);
    }
    Err("前の背景に戻せませんでした".into())
}
/// 今の壁紙の目印。変わったときだけ、絵を読み直す
type Sign = Vec<((i32, i32, i32, i32), String, Option<SystemTime>, i32, u32)>;
fn sign() -> windows::core::Result<Sign> {
    let w = papers()?;
    let mut v = vec![];
    unsafe {
        let how = w.GetPosition()?.0;
        let ground = w.GetBackgroundColor().map_or(0, |c| c.0);
        for i in 0..w.GetMonitorDevicePathCount()? {
            let Ok(id) = w.GetMonitorDevicePathAt(i).map(string) else { continue };
            let id = HSTRING::from(id);
            let Ok(r) = w.GetMonitorRECT(&id) else { continue };
            if r.right - r.left < 200 || r.bottom - r.top < 200 {
                continue;
            }
            let p = w.GetWallpaper(&id).map(string).unwrap_or_default();
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            v.push(((r.left, r.top, r.right, r.bottom), p, t, how, ground));
        }
    }
    Ok(v)
}
/// 画面ごとの壁紙を聞けないときの予備。全部の画面で同じ絵とみなす
fn sign_plain() -> Option<Sign> {
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER};
    let mut b = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), Default::default()).ok()? };
    let p = super::apps::text(&b);
    let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
    Some(monitors().iter().map(|m| ((m.mon.left, m.mon.top, m.mon.right, m.mon.bottom), p.clone(), Some(t), DWPOS_FILL.0, 0)).collect())
}
fn backs(s: &Sign, id: &mut u64) -> Vec<((i32, i32, i32, i32), Back)> {
    let mut last: Option<(String, image::RgbImage)> = None;
    let (x, y) = (s.iter().map(|s| s.0 .0).min().unwrap_or(0), s.iter().map(|s| s.0 .1).min().unwrap_or(0));
    let (x1, y1) = (s.iter().map(|s| s.0 .2).max().unwrap_or(0), s.iter().map(|s| s.0 .3).max().unwrap_or(0));
    s.iter().filter_map(|(r, path, _, how, ground)| {
        let ground = [*ground as u8, (*ground >> 8) as u8, (*ground >> 16) as u8];
        if last.as_ref().is_none_or(|l| l.0 != *path) {
            let pic = if path.is_empty() { None } else { picture(path) };
            // 壁紙はあるのに読めない形式のときは、ガラスにしない
            if pic.is_none() && !path.is_empty() {
                return None;
            }
            last = Some((path.clone(), pic.unwrap_or_else(|| image::RgbImage::from_pixel(1, 1, image::Rgb(ground)))));
        }
        let pic = &last.as_ref()?.1;
        let fit = match DESKTOP_WALLPAPER_POSITION(*how) {
            DWPOS_STRETCH => Fit::Stretch,
            DWPOS_FIT => Fit::Inside,
            DWPOS_SPAN => Fit::Span(r.0 - x, r.1 - y, x1 - x, y1 - y),
            _ => Fit::Fill,
        };
        *id += 1;
        Some((*r, Back::new(*id, pic, (pic.width() as usize, pic.height() as usize), ((r.2 - r.0) as usize, (r.3 - r.1) as usize), fit, ground)?))
    }).collect()
}
fn picture(p: &str) -> Option<image::RgbImage> {
    let mut r = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(16000);
    l.max_image_height = Some(16000);
    r.limits(l);
    Some(r.decode().ok()?.into_rgb8())
}
pub fn painted() -> bool {
    before().exists()
}

pub fn thread(mut on: bool, mut glass: bool, todo: Receiver<Ask>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut k = Keeper::default();
        k.saved = load();
        let start = Instant::now();
        let mut wall = SystemTime::now();
        let mut busy = Instant::now();
        let say = |a: &str, b: String| tell(News::Say(a.into(), b));
        let (mut known, mut looked, mut id) = (Sign::new(), None::<Instant>, 0);
        loop {
            if glass && looked.is_none_or(|t| t.elapsed() > Duration::from_secs(9)) {
                looked = Some(Instant::now());
                match sign().ok().or_else(sign_plain) {
                    Some(s) if s != known => {
                        let v = backs(&s, &mut id);
                        conf::log(&format!("ガラス用に壁紙を読みました（{}/{}画面）", v.len(), s.len()));
                        known = s;
                        tell(News::Glass(v));
                    }
                    _ => {}
                }
            }
            // 画面が変わったあとの1分だけ、こまめに見る
            let nap = if busy.elapsed() < Duration::from_secs(70) { 2 } else { 10 };
            let ask = match todo.recv_timeout(Duration::from_secs(nap)) {
                Ok(a) => Some(a),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            };
            let now = start.elapsed().as_secs_f64();
            // 時計が大きく進んでいたら、知らせがなくてもスリープしていたとみなす
            if wall.elapsed().map_or(true, |d| d > Duration::from_secs(nap + 20)) {
                conf::log("スリープから戻ったようです");
                k.stir(now);
                busy = Instant::now();
            }
            wall = SystemTime::now();
            let (key, at, main) = layout();
            match ask {
                Some(Ask::Stir) => {
                    looked = None;
                    k.stir(now);
                    busy = Instant::now();
                    continue;
                }
                Some(Ask::Watch(b)) => {
                    on = b;
                    k.stir(now);
                    if b {
                        k.saved = load();
                    }
                }
                Some(Ask::Remember) => {
                    let v = read();
                    if v.is_empty() {
                        say("アイコンを読めませんでした", "少し待ってから、もう一度試してください".into());
                    } else {
                        k.remember(&key, &v);
                        save(&k);
                        conf::log(&format!("並びを覚えました（手動、{}個）", v.len()));
                        say("アイコンの並びを覚えました", format!("{}個。崩れたら、自動でここに戻します", v.len()));
                    }
                    continue;
                }
                Some(Ask::PutBack) => {
                    let off = k.off(&key, &read());
                    let n = off.len();
                    match put(&off) {
                        _ if k.known(&key).is_none() => say("まだ並びを覚えていません", "先に「今の並びを覚える」を選んでください".into()),
                        Ok(_) if n == 0 => say("もう覚えた並びになっています", "動かすものはありませんでした".into()),
                        Ok(_) => say("アイコンを元の場所に戻しました", format!("{n}個")),
                        Err(e) => say("戻せませんでした", why(&e)),
                    }
                    continue;
                }
                Some(Ask::Glass(b)) => {
                    (glass, looked) = (b, None);
                    known.clear();
                    if !b {
                        tell(News::Glass(vec![]));
                    }
                    continue;
                }
                Some(Ask::Paint(h)) => {
                    looked = None;
                    say("背景を描いています", "画面の大きさに合わせて描くので、少し待ってください".into());
                    match paint(h) {
                        Ok(n) => say("背景を変えました", format!("{n}画面。元の背景には、いつでも戻せます")),
                        Err(e) => say("背景を変えられませんでした", e),
                    }
                    continue;
                }
                Some(Ask::Unpaint) => {
                    looked = None;
                    match unpaint() {
                        Ok(_) => say("元の背景に戻しました", "なぎさの背景は、また選べます".into()),
                        Err(e) => say("背景を戻せませんでした", e),
                    }
                    continue;
                }
                None => {}
            }
            let Some(m) = main.filter(|_| on) else { continue };
            let items = read();
            // アイコンの場所は、全部の画面の左上から数えている
            let act = k.step(now, &key, &items, |x, y| (m.0..m.2).contains(&(x + at.0)) && (m.1..m.3).contains(&(y + at.1)));
            match act {
                Act::Nothing => {}
                Act::Save => {
                    k.remember(&key, &items);
                    save(&k);
                    conf::log(&format!("並びを覚えました（{}個）", items.len()));
                }
                Act::Restore(v) => {
                    busy = Instant::now();
                    match put(&v) {
                        Ok(n) => conf::log(&format!("アイコンを戻しました（{n}/{}個）", v.len())),
                        Err(e) => conf::log(&format!("アイコンを戻せませんでした: {e}")),
                    }
                }
            }
        }
    });
}
fn why(e: &str) -> String {
    if e == "自動整列" {
        "デスクトップを右クリックして「表示」→「アイコンの自動整列」をオフにしてください".into()
    } else {
        e.into()
    }
}
