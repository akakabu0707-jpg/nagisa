//! 音量。出口（スピーカーなど）ごと、アプリごとの音量と、使う出口の切り替え。
//! 全部このファイルのスレッドの中だけで動く。ここで何か失敗しても、音が変わらないだけで済む。
#![allow(non_snake_case)]
use super::apps::{about, path_of, words, Raw};
use super::feeds::News;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

#[derive(Clone)]
pub struct Voice {
    pub key: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
}
#[derive(Clone)]
pub struct Out {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    pub main: bool,
    pub voices: Vec<Voice>,
}
#[derive(Clone)]
pub struct Heard {
    /// 今使っている出口の音量
    pub main: Option<(f32, bool)>,
    /// 一覧を開いている間だけ
    pub outs: Option<Vec<Out>>,
    /// 初めて見たアプリの絵
    pub icons: Vec<(String, Raw)>,
}
pub enum Turn {
    Open(bool),
    /// 使っている出口を、少しだけ上げ下げ
    By(f32),
    Set(String, Option<String>, f32),
    Mute(String, Option<String>),
    Use(String),
}

/// 使う出口を切り替える、Windowsの中の仕組み。公開はされていないが、
/// 音量アプリの多くが同じものを使っている。変えるのは「既定の出口」だけ。
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn GetMixFormat(&self, a: PCWSTR, b: *mut *mut c_void) -> HRESULT;
    unsafe fn GetDeviceFormat(&self, a: PCWSTR, b: i32, c: *mut *mut c_void) -> HRESULT;
    unsafe fn ResetDeviceFormat(&self, a: PCWSTR) -> HRESULT;
    unsafe fn SetDeviceFormat(&self, a: PCWSTR, b: *mut c_void, c: *mut c_void) -> HRESULT;
    unsafe fn GetProcessingPeriod(&self, a: PCWSTR, b: i32, c: *mut i64, d: *mut i64) -> HRESULT;
    unsafe fn SetProcessingPeriod(&self, a: PCWSTR, b: *mut i64) -> HRESULT;
    unsafe fn GetShareMode(&self, a: PCWSTR, b: *mut c_void) -> HRESULT;
    unsafe fn SetShareMode(&self, a: PCWSTR, b: *mut c_void) -> HRESULT;
    unsafe fn GetPropertyValue(&self, a: PCWSTR, b: *const c_void, c: *mut c_void) -> HRESULT;
    unsafe fn SetPropertyValue(&self, a: PCWSTR, b: *const c_void, c: *mut c_void) -> HRESULT;
    unsafe fn SetDefaultEndpoint(&self, a: PCWSTR, role: i32) -> HRESULT;
    unsafe fn SetEndpointVisibility(&self, a: PCWSTR, b: i32) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

const SYSTEM: &str = "system";

struct Ears {
    list: IMMDeviceEnumerator,
    names: HashMap<String, String>,
    icons: Vec<(String, Raw)>,
    /// 開いている間は、並びを変えない
    order: Vec<String>,
}
impl Ears {
    fn id(d: &IMMDevice) -> Result<String> {
        unsafe {
            let p = d.GetId()?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            Ok(s)
        }
    }
    fn main(&self) -> Result<IMMDevice> {
        unsafe { self.list.GetDefaultAudioEndpoint(eRender, eConsole) }
    }
    fn device(&self, id: &str) -> Result<IMMDevice> {
        unsafe { self.list.GetDevice(&HSTRING::from(id)) }
    }
    fn knob(d: &IMMDevice) -> Result<IAudioEndpointVolume> {
        unsafe { d.Activate(CLSCTX_ALL, None) }
    }
    /// 出口から音を出しているアプリ。(目印、プロセス番号、つまみ)
    fn voices(d: &IMMDevice) -> Result<Vec<(String, u32, ISimpleAudioVolume)>> {
        unsafe {
            let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
            let e = m.GetSessionEnumerator()?;
            let mut v = vec![];
            for i in 0..e.GetCount()? {
                let Ok(s) = e.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if s.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                    continue;
                }
                let pid = s.GetProcessId().unwrap_or(0);
                let key = if s.IsSystemSoundsSession() == HRESULT(0) || pid == 0 { SYSTEM.to_string() } else { path_of(pid) };
                if let (false, Ok(k)) = (key.is_empty(), s.cast::<ISimpleAudioVolume>()) {
                    v.push((key, pid, k));
                }
            }
            Ok(v)
        }
    }
    fn look(&mut self) -> Result<Vec<Out>> {
        unsafe {
            let main = self.main().and_then(|d| Self::id(&d)).unwrap_or_default();
            let all = self.list.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut outs = vec![];
            for i in 0..all.GetCount()? {
                let Ok(d) = all.Item(i) else { continue };
                let (Ok(id), Ok(k)) = (Self::id(&d), Self::knob(&d)) else { continue };
                let name = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).ok().and_then(|v| words(&v)).unwrap_or_default();
                let mut voices: Vec<Voice> = vec![];
                for (key, pid, k) in Self::voices(&d).unwrap_or_default() {
                    let (v, m) = (k.GetMasterVolume().unwrap_or(1.0), k.GetMute().is_ok_and(|m| m.as_bool()));
                    // ブラウザのように音の出どころが何個もあるアプリは、1つにまとめる
                    if let Some(o) = voices.iter_mut().find(|o| o.key == key) {
                        o.volume = o.volume.max(v);
                        o.mute &= m;
                        continue;
                    }
                    if !self.names.contains_key(&key) {
                        let n = if key == SYSTEM { "システム音".into() } else {
                            match about(pid) {
                                Some((_, n, i)) => {
                                    if let Some(i) = i {
                                        self.icons.push((key.clone(), i));
                                    }
                                    n
                                }
                                None => continue,
                            }
                        };
                        self.names.insert(key.clone(), n);
                    }
                    voices.push(Voice { name: self.names[&key].clone(), key, volume: v, mute: m });
                }
                voices.sort_by(|a, b| (a.key == SYSTEM, &a.name).cmp(&(b.key == SYSTEM, &b.name)));
                outs.push(Out { main: id == main, id, name: if name.is_empty() { "音の出口".into() } else { name }, volume: k.GetMasterVolumeLevelScalar().unwrap_or(0.0), mute: k.GetMute().is_ok_and(|m| m.as_bool()), voices });
            }
            // 開いたときは使っている出口を一番上に。そのあとは、切り替えても場所を動かさない
            outs.sort_by(|a, b| (!a.main, &a.name, &a.id).cmp(&(!b.main, &b.name, &b.id)));
            for o in &outs {
                if !self.order.contains(&o.id) {
                    self.order.push(o.id.clone());
                }
            }
            outs.sort_by_key(|o| self.order.iter().position(|i| *i == o.id));
            Ok(outs)
        }
    }
    fn act(&mut self, t: Turn) -> Result<()> {
        unsafe {
            match t {
                Turn::Open(_) => {}
                Turn::By(d) => {
                    let k = Self::knob(&self.main()?)?;
                    let v = ((k.GetMasterVolumeLevelScalar()? + d) * 100.0).round().clamp(0.0, 100.0) / 100.0;
                    k.SetMasterVolumeLevelScalar(v, std::ptr::null())?;
                }
                Turn::Set(id, None, v) => Self::knob(&self.device(&id)?)?.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null())?,
                Turn::Set(id, Some(key), v) => {
                    for (_, _, k) in Self::voices(&self.device(&id)?)?.into_iter().filter(|x| x.0 == key) {
                        k.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null())?;
                    }
                }
                Turn::Mute(id, None) => {
                    let k = Self::knob(&self.device(&id)?)?;
                    k.SetMute(!k.GetMute()?.as_bool(), std::ptr::null())?;
                }
                Turn::Mute(id, Some(key)) => {
                    let all: Vec<_> = Self::voices(&self.device(&id)?)?.into_iter().filter(|x| x.0 == key).collect();
                    let on = all.iter().all(|x| x.2.GetMute().is_ok_and(|m| m.as_bool()));
                    for (_, _, k) in all {
                        k.SetMute(!on, std::ptr::null())?;
                    }
                }
                Turn::Use(id) => {
                    let p: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
                    let id = HSTRING::from(id);
                    // ふつうの音、音楽、通話の3つとも切り替える
                    for role in 0..3 {
                        p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()?;
                    }
                }
            }
            Ok(())
        }
    }
}

pub fn thread(todo: Receiver<Turn>, tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        let list = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        };
        let Ok(list) = list else { return super::conf::log("音量の仕組みを使えません") };
        let mut e = Ears { list, names: HashMap::new(), icons: vec![], order: vec![] };
        let mut open = false;
        let mut was = None;
        loop {
            let mut all = vec![];
            match todo.recv_timeout(Duration::from_millis(if open { 400 } else { 1000 })) {
                Ok(t) => all.push(t),
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            while let Ok(t) = todo.try_recv() {
                // つまみを動かしている間は、最後の値だけでいい
                if let (Turn::Set(a, b, _), Some(Turn::Set(c, d, _))) = (&t, all.last()) {
                    if a == c && b == d {
                        all.pop();
                    }
                }
                all.push(t);
            }
            for t in all {
                if let Turn::Open(o) = t {
                    open = o;
                    e.order.clear();
                }
                if let Err(x) = e.act(t) {
                    super::conf::log(&format!("音量の操作に失敗: {x}"));
                }
            }
            let main = e.main().and_then(|d| Ears::knob(&d)).and_then(|k| unsafe { Ok((k.GetMasterVolumeLevelScalar()?, k.GetMute()?.as_bool())) }).ok();
            let outs = open.then(|| e.look().unwrap_or_default());
            if open || main != was {
                was = main;
                tell(News::Sound(Heard { main, outs, icons: std::mem::take(&mut e.icons) }));
            }
        }
    });
}
