//! 別のスレッドで集めるもの：窓の一覧、再生中の曲、CPU・メモリ、音量。
//! ここが固まっても、画面と安全装置は動き続ける。
use super::apps::{Desk, Finder, Info, Raw};
use super::conf::Pin;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::Media::Control::*;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Clone)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub at: f32,
    pub len: f32,
    pub seen: Instant,
    /// 曲が変わったときだけ入っている
    pub art: Option<Option<Raw>>,
}
pub enum News {
    Apps(Vec<Info>, Vec<Desk>),
    Load(f32, f32, Option<f32>),
    Sound(super::sound::Heard),
    /// 入っているアプリの一覧（id、名前）
    Items(Vec<(String, String)>),
    Icon(String, Option<Raw>),
    /// お知らせのカード
    Say(String, String),
    Media(Option<Playing>),
}
pub enum Ask {
    Look,
    /// 窓が最大化されたり、前の窓が変わったりした。急いで見直す
    Turned,
    Pins(Vec<Pin>),
}
/// 入っているアプリを調べ、頼まれたアイコンを取ってくる
pub fn items_thread(ask: Receiver<String>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        tell(News::Items(super::apps::installed()));
        while let Ok(id) = ask.recv() {
            if id.is_empty() {
                // スタートを開いたとき。新しく入れたアプリも出るように
                tell(News::Items(super::apps::installed()));
            } else {
                let i = super::apps::icon_of(&id);
                tell(News::Icon(id, i));
            }
        }
    });
}
pub enum Do {
    Toggle,
    Next,
    Prev,
}

pub fn windows_thread(ask: Receiver<Ask>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut f = Finder::default();
        let mut pins = vec![];
        loop {
            match ask.recv_timeout(Duration::from_millis(if f.fresh() { 110 } else { 1000 })) {
                Ok(Ask::Pins(p)) => pins = p,
                Ok(Ask::Turned) => f.turned = Some(Instant::now()),
                Ok(Ask::Look) => {
                    // まとめて来るので、少し待って1回で済ませる
                    std::thread::sleep(Duration::from_millis(60));
                    while let Ok(a) = ask.try_recv() {
                        match a {
                            Ask::Pins(p) => pins = p,
                            Ask::Turned => f.turned = Some(Instant::now()),
                            Ask::Look => {}
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            let (a, d) = f.look(&pins);
            tell(News::Apps(a, d));
        }
    });
}

/// 忙しさ。CPU、GPU、メモリ
pub fn load_thread(tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let mut old = (0, 0);
        let mut gpu = Gpu::new();
        loop {
            let (mut i, mut k, mut u) = Default::default();
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() && GlobalMemoryStatusEx(&mut m).is_ok() {
                // カーネルの時間には、休んでいる時間も入っている
                let (idle, all) = (n(i), n(k) + n(u));
                let d = all.saturating_sub(old.1).max(1);
                let c = 1.0 - (idle.saturating_sub(old.0) as f32 / d as f32).min(1.0);
                if old.1 != 0 {
                    tell(News::Load(c, m.dwMemoryLoad as f32 / 100.0, gpu.as_mut().and_then(Gpu::read)));
                }
                old = (idle, all);
            }
            std::thread::sleep(Duration::from_millis(2000));
        }
    });
}
/// タスクマネージャーと同じ数え方：仕事の種類（3D、計算、動画など）ごとに足して、一番忙しいもの。
struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}
impl Gpu {
    fn new() -> Option<Gpu> {
        unsafe {
            let (mut query, mut counter) = Default::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Gpu { query, counter })
        }
    }
    fn read(&mut self) -> Option<f32> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut n) = (0, 0);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut n, None);
            if size == 0 || size > 16 << 20 {
                return None;
            }
            // 並びをそろえるために u64 で場所を取る
            let mut b = vec![0u64; size as usize / 8 + 1];
            let items = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut n, Some(items)) != 0 {
                return None;
            }
            let mut sum = std::collections::HashMap::<String, f64>::new();
            for i in std::slice::from_raw_parts(items, n as usize) {
                if i.FmtValue.CStatus > 1 {
                    continue;
                }
                // 例: pid_1234_luid_0x0_0xABCD_phys_0_eng_3_engtype_3D。同じ仕事場（luidからengまで）で足す
                let name = i.szName.to_string().unwrap_or_default();
                let key = name.find("luid").map_or(name.as_str(), |k| &name[k..]).to_string();
                *sum.entry(key).or_default() += i.FmtValue.Anonymous.doubleValue;
            }
            Some((sum.values().cloned().fold(0.0, f64::max) / 100.0).clamp(0.0, 1.0) as f32)
        }
    }
}

type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Session = GlobalSystemMediaTransportControlsSession;

fn seconds(t: TimeSpan) -> f32 {
    t.Duration as f32 / 1e7
}
fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}
/// Windowsが選んだものより、実際に鳴っているものを先に見る
fn session(m: &Manager) -> Option<Session> {
    let cur = m.GetCurrentSession().ok();
    if cur.as_ref().is_some_and(is_playing) {
        return cur;
    }
    let v = m.GetSessions().ok()?;
    (0..v.Size().ok()?).filter_map(|i| v.GetAt(i).ok()).find(is_playing).or(cur)
}
fn cover(r: IRandomAccessStreamReference) -> Option<Raw> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?.min(8 << 20) as u32;
    let d = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    let n = d.LoadAsync(n).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    d.ReadBytes(&mut b).ok()?;
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(5000);
    l.max_image_height = Some(5000);
    r.limits(l);
    let i = r.decode().ok()?;
    let i = if i.width().max(i.height()) > 384 { i.thumbnail(384, 384) } else { i }.into_rgba8();
    Some(Raw(i.width(), i.height(), i.into_raw()))
}

pub fn media_thread(todo: Receiver<Do>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut manager: Option<Manager> = None;
        let mut was = (String::new(), String::new());
        let mut tries = 0;
        let mut had = false;
        loop {
            let ask = match todo.recv_timeout(Duration::from_millis(if had { 800 } else { 1500 })) {
                Ok(d) => Some(d),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            };
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|a| a.join()).ok();
                if manager.is_none() {
                    // 使えない環境で、いつまでも聞き続けない
                    tries += 1;
                    std::thread::sleep(Duration::from_secs(if tries > 5 { 60 } else { 3 }));
                    continue;
                }
            }
            let s = manager.as_ref().and_then(session);
            if let (Some(s), Some(d)) = (&s, ask) {
                let _ = match d {
                    Do::Toggle => s.TryTogglePlayPauseAsync(),
                    Do::Next => s.TrySkipNextAsync(),
                    Do::Prev => s.TrySkipPreviousAsync(),
                }.and_then(|a| a.join());
                std::thread::sleep(Duration::from_millis(120));
            }
            let now = s.and_then(|s| {
                let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
                let title = p.Title().ok()?.to_string();
                if title.is_empty() {
                    return None;
                }
                let artist = p.Artist().map(|a| a.to_string()).unwrap_or_default();
                let playing = is_playing(&s);
                let (mut at, mut len) = (0.0, 0.0);
                if let Ok(t) = s.GetTimelineProperties() {
                    at = t.Position().map(seconds).unwrap_or(0.0);
                    len = t.EndTime().map(seconds).unwrap_or(0.0);
                    // 位置はたまにしか更新されないので、経った時間を足す
                    if let (true, Ok(u)) = (playing, t.LastUpdatedTime()) {
                        let now = unsafe { GetSystemTimeAsFileTime() };
                        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
                        let gone = (now - u.UniversalTime) as f64 / 1e7;
                        if (0.0..36000.0).contains(&gone) {
                            at += gone as f32;
                        }
                    }
                    if len > 0.0 {
                        at = at.min(len);
                    }
                }
                let key = (title.clone(), artist.clone());
                // 絵は曲名より少し遅れて届くことがある
                let art = (key != was).then(|| {
                    was = key;
                    let first = p.Thumbnail().ok().and_then(cover);
                    first.or_else(|| {
                        std::thread::sleep(Duration::from_millis(500));
                        s.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Thumbnail().ok().and_then(cover)
                    })
                });
                Some(Playing { title, artist, playing, at, len, seen: Instant::now(), art })
            });
            if now.is_none() {
                was = Default::default();
            }
            if now.is_some() || had {
                had = now.is_some();
                tell(News::Media(now));
            }
        }
    });
}
