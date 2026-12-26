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
    /// Windowsキーでも、なぎさのスタートを開く
    pub winkey: bool,
    /// 音の出口の並び。上から順に
    pub outs: Vec<String>,
    pub wishes: Vec<crate::mix::Wish>,
    /// アイコンの並び。自分で並べ替えてから使う
    pub order: Vec<String>,
    /// アイコンの番をしない
    pub noicons: bool,
    /// ガラスの質感を使わない
    pub noglass: bool,
    /// 後ろの窓を透かさない（壁紙だけのガラスにする）
    pub nolive: bool,
}
impl Conf {
    pub fn load() -> Conf {
        let mut c = Conf::default();
        for l in std::fs::read_to_string(dir().join("config.txt")).unwrap_or_default().lines() {
            if let Some(v) = l.strip_prefix("confirmed=") {
                c.confirmed = v.into();
            } else if l == "noicons=1" {
                c.noicons = true;
            } else if l == "nolive=1" {
                c.nolive = true;
            } else if l == "noglass=1" {
                c.noglass = true;
            } else if l == "winkey=1" {
                c.winkey = true;
            } else if let Some(v) = l.strip_prefix("wish=") {
                let p: Vec<_> = v.split('\t').collect();
                if let [out, key, volume, mute] = p[..] {
                    c.wishes.push(crate::mix::Wish { out: out.into(), key: key.into(), volume: volume.parse().unwrap_or(1.0), mute: mute == "1" });
                }
            } else if let Some(v) = l.strip_prefix("order=") {
                c.order.push(super::apps::same_app(v));
            } else if let Some(v) = l.strip_prefix("out=") {
                c.outs.push(v.into());
            } else if l == "pins" {
                c.pins.get_or_insert_default();
            } else if let Some(v) = l.strip_prefix("pin=") {
                let p: Vec<_> = v.split('\t').collect();
                if let [id, launch, name] = p[..] {
                    // 版の番号が入った場所で覚えていたものは、番号のない形に直す
                    let id = super::apps::same_app(id);
                    let v = c.pins.get_or_insert_default();
                    if !v.iter().any(|p| p.id == id) {
                        v.push(Pin { id, launch: launch.into(), name: name.into() });
                    }
                }
            }
        }
        c
    }
    pub fn save(&self) {
        let mut s = format!("confirmed={}\n", self.confirmed);
        if self.noicons {
            s += "noicons=1\n";
        }
        if self.nolive {
            s += "nolive=1\n";
        }
        if self.noglass {
            s += "noglass=1\n";
        }
        if self.winkey {
            s += "winkey=1\n";
        }
        self.order.iter().for_each(|o| s += &format!("order={o}\n"));
        self.outs.iter().for_each(|o| s += &format!("out={o}\n"));
        self.wishes.iter().for_each(|w| s += &format!("wish={}\t{}\t{:.2}\t{}\n", w.out, w.key, w.volume, w.mute as u8));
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
    /// exeの中身から作る印。中身が同じなら、アップデートしても確認を繰り返さない
    pub fn stamp() -> String {
        static ONE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        ONE.get_or_init(|| {
            let b = std::env::current_exe().and_then(std::fs::read).unwrap_or_default();
            let h = b.iter().fold(0xcbf29ce484222325u64, |h, c| (h ^ *c as u64).wrapping_mul(0x100000001b3));
            format!("{}-{h:016x}", env!("CARGO_PKG_VERSION"))
        }).clone()
    }
}
