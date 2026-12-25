//! 設定と記録。%LOCALAPPDATA%\Nagisa の中だけに書く。
use std::io::Write;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Nagisa");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// 困ったときに見せてもらうための記録。窓の名前や曲名は書かない。
pub fn log(s: &str) {
    let p = dir().join("log.txt");
    if p.metadata().is_ok_and(|m| m.len() > 200_000) {
        let _ = std::fs::rename(&p, dir().join("log-old.txt"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let _ = writeln!(f, "{:02}/{:02} {:02}:{:02}:{:02} [{}] {s}", t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, std::process::id());
    }
}

/// タスクバーを置き換えている間だけある目印。残っていたら、前回は普通に終わっていない。
pub fn running() -> bool {
    dir().join("running").exists()
}
pub fn set_running(on: bool) {
    let p = dir().join("running");
    let _ = if on { std::fs::write(p, "1") } else { std::fs::remove_file(p) };
}

#[derive(Clone, PartialEq)]
pub struct Pin {
    pub id: String,
    pub launch: String,
    pub name: String,
}
#[derive(Clone, Default)]
pub struct Conf {
    /// 「使う」を押したときのexeの印。作り直したら、もう一度確かめてもらう
    pub confirmed: String,
    pub pins: Option<Vec<Pin>>,
}
impl Conf {
    pub fn load() -> Conf {
        let mut c = Conf::default();
        for l in std::fs::read_to_string(dir().join("config.txt")).unwrap_or_default().lines() {
            if let Some(v) = l.strip_prefix("confirmed=") {
                c.confirmed = v.into();
            } else if l == "pins" {
                c.pins.get_or_insert_default();
            } else if let Some(v) = l.strip_prefix("pin=") {
                let p: Vec<_> = v.split('\t').collect();
                if let [id, launch, name] = p[..] {
                    c.pins.get_or_insert_default().push(Pin { id: id.into(), launch: launch.into(), name: name.into() });
                }
            }
        }
        c
    }
    pub fn save(&self) {
        let mut s = format!("confirmed={}\n", self.confirmed);
        if let Some(p) = &self.pins {
            s += "pins\n";
            p.iter().for_each(|p| s += &format!("pin={}\t{}\t{}\n", p.id, p.launch, p.name));
        }
        // 書いている途中で電源が切れても、前の設定が残る
        let (a, b) = (dir().join("config.new"), dir().join("config.txt"));
        if std::fs::write(&a, s).is_ok() {
            let _ = std::fs::rename(a, b);
        }
    }
    pub fn stamp() -> String {
        let m = std::env::current_exe().ok().and_then(|p| p.metadata().ok());
        let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}-{t}-{}", env!("CARGO_PKG_VERSION"), m.map_or(0, |m| m.len()))
    }
}
