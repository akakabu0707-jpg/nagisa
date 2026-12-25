//! 別のスレッドで集めるもの：窓の一覧、再生中の曲、CPU・メモリ、音量。
//! ここが固まっても、画面と安全装置は動き続ける。
use super::apps::{Desk, Finder, Info, Raw};
use super::conf::Pin;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::Foundation::TimeSpan;
use windows::Media::Control::*;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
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
    Load(f32, f32),
    Volume(Option<(f32, bool)>),
    Media(Option<Playing>),
}
pub enum Ask {
    Look,
    Pins(Vec<Pin>),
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
            match ask.recv_timeout(Duration::from_millis(1500)) {
                Ok(Ask::Pins(p)) => pins = p,
                Ok(Ask::Look) => {
                    // まとめて来るので、少し待って1回で済ませる
                    std::thread::sleep(Duration::from_millis(60));
                    while let Ok(a) = ask.try_recv() {
                        if let Ask::Pins(p) = a {
                            pins = p;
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

/// 音量と忙しさ。数字を受け取ったら、その分だけ音量を変える。
pub fn load_thread(turn: Receiver<f32>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let mut old = (0, 0);
        let mut next = Instant::now();
        let mut was = None;
        loop {
            let end = || -> windows::core::Result<IAudioEndpointVolume> {
                let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                e.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
            };
            let by = match turn.recv_timeout(Duration::from_millis(1000)) {
                Ok(mut d) => {
                    while let Ok(x) = turn.try_recv() {
                        d += x;
                    }
                    d
                }
                Err(RecvTimeoutError::Timeout) => 0.0,
                Err(_) => return,
            };
            let v = end().and_then(|e| {
                let mut v = e.GetMasterVolumeLevelScalar()?;
                if by != 0.0 {
                    v = ((v + by) * 100.0).round().clamp(0.0, 100.0) / 100.0;
                    e.SetMasterVolumeLevelScalar(v, std::ptr::null())?;
                }
                Ok((v, e.GetMute()?.as_bool()))
            }).ok();
            if v != was {
                was = v;
                tell(News::Volume(v));
            }
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_millis(1900);
                let (mut i, mut k, mut u) = Default::default();
                let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
                if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() && GlobalMemoryStatusEx(&mut m).is_ok() {
                    // カーネルの時間には、休んでいる時間も入っている
                    let (idle, all) = (n(i), n(k) + n(u));
                    let d = all.saturating_sub(old.1).max(1);
                    let c = 1.0 - (idle.saturating_sub(old.0) as f32 / d as f32).min(1.0);
                    if old.1 != 0 {
                        tell(News::Load(c, m.dwMemoryLoad as f32 / 100.0));
                    }
                    old = (idle, all);
                }
            }
        }
    });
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
