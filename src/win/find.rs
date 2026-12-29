//! スタートでのファイル探し。まずWindowsが作ってある索引に聞き、少なければ浅い場所から自分で見て回る。
//! どれも別のスレッドで動き、止まってもバーには影響しない。ファイルには何も書かない。
use super::apps::norm;
use super::feeds::News;
use crate::guess;
use std::collections::{HashSet, VecDeque};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::{BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: String,
    pub name: String,
    pub place: String,
    pub dir: bool,
}
/// 番号、言葉、打ち間違いとみてもよいか
pub type Ask = (u64, String, bool);
/// 一度に見せる数
pub const MOST: usize = 8;
/// 見て回るのにかける時間
const WALK: Duration = Duration::from_millis(2500);

/// いま探している番号。変わったら、前の分はそこでやめる
static NOW: AtomicU64 = AtomicU64::new(0);
pub fn next() -> u64 {
    NOW.fetch_add(1, SeqCst) + 1
}
pub fn is(g: u64) -> bool {
    NOW.load(SeqCst) == g
}

/// 1文字だけの英数字では、何でも当たってしまうので探さない
pub fn worth(q: &str) -> bool {
    let q = q.trim();
    q.chars().count() > 1 || q.chars().any(|c| !c.is_ascii())
}
pub fn matches(name: &str, q: &str) -> bool {
    let (n, q) = (norm(name), norm(q));
    q.split_whitespace().all(|w| n.contains(w)) || guess::file(&n, &q)
}

pub fn thread(ask: Receiver<Ask>, tell: impl Fn(News) + Send + 'static) {
    let (to, r) = channel::<(u64, String, Sender<Vec<Hit>>)>();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        while let Ok(mut m) = r.recv() {
            while let Ok(n) = r.try_recv() {
                m = n;
            }
            let _ = m.2.send(if is(m.0) { index(&m.1) } else { vec![] });
        }
    });
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        while let Ok(mut m) = ask.recv() {
            // 打っている途中では探し始めない
            loop {
                match ask.recv_timeout(Duration::from_millis(160)) {
                    Ok(n) => m = n,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(_) => return,
                }
            }
            let (g, q, slip) = m;
            if !is(g) {
                continue;
            }
            let (back, got) = channel();
            let _ = to.send((g, q.clone(), back));
            // 索引が返事をしなくても、待ち続けない
            let mut v = got.recv_timeout(Duration::from_millis(1500)).unwrap_or_default();
            if !is(g) {
                continue;
            }
            if !v.is_empty() {
                tell(News::Files(g, v.clone()));
            }
            if v.len() < MOST {
                let n = v.len();
                walk(roots(), &q, slip, &mut v, WALK, &|| is(g));
                if v.len() > n && is(g) {
                    tell(News::Files(g, v));
                }
            }
        }
    });
}

fn hit(p: &Path, dir: bool) -> Option<Hit> {
    let name = p.file_name()?.to_string_lossy().into_owned();
    Some(Hit { name, place: p.parent()?.display().to_string(), path: p.display().to_string(), dir })
}
/// アプリの中身やWindowsの中は、探しものではないので出さない
fn dull(p: &str) -> bool {
    let l = p.to_lowercase();
    [r"\appdata\", r"\windows\", r"\programdata\", r"\program files", r"\$recycle.bin\", r"\node_modules\", r"\."].iter().any(|w| l.contains(w))
}
/// 名前の頭から合うものを先に
fn sort(v: &mut [Hit], q: &str) {
    let q = norm(q);
    let w = q.split_whitespace().next().unwrap_or("").to_string();
    v.sort_by_key(|h| !norm(&h.name).starts_with(&w));
}

// ---- Windowsの索引 ----
fn sql(q: &str) -> String {
    let mut s = "SELECT TOP 300 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:'".to_string();
    for w in q.split_whitespace().take(6) {
        let mut l = String::new();
        for c in w.chars().filter(|c| !c.is_control()) {
            match c {
                '\'' => l += "''",
                '%' | '_' | '[' => l.extend(['[', c, ']']),
                c => l.push(c),
            }
        }
        s += &format!(" AND System.FileName LIKE '%{l}%'");
    }
    s + " ORDER BY System.DateModified DESC"
}
fn call(o: &IDispatch, name: &str, how: DISPATCH_FLAGS, args: &[VARIANT]) -> windows::core::Result<VARIANT> {
    unsafe {
        let n = HSTRING::from(name);
        let mut id = 0;
        o.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(n.as_ptr()), 1, 0x400, &mut id)?;
        // 後ろの引数から順に並べる決まり
        let mut a: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let p = DISPPARAMS { rgvarg: a.as_mut_ptr(), cArgs: a.len() as u32, ..Default::default() };
        let mut out = VARIANT::default();
        let mut why = EXCEPINFO::default();
        if let Err(e) = o.Invoke(id, &GUID::zeroed(), 0x400, how, &p, Some(&mut out), Some(&mut why), None) {
            // 文字列は受け取った側が片付ける決まり
            let text = std::mem::ManuallyDrop::take(&mut why.bstrDescription);
            drop(std::mem::ManuallyDrop::take(&mut why.bstrSource));
            drop(std::mem::ManuallyDrop::take(&mut why.bstrHelpFile));
            return Err(windows::core::Error::new(e.code(), text.to_string()));
        }
        Ok(out)
    }
}
fn paths(q: &str) -> windows::core::Result<Vec<String>> {
    unsafe {
        let id = CLSIDFromProgID(windows::core::w!("ADODB.Connection"))?;
        let c: IDispatch = CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER)?;
        call(&c, "Open", DISPATCH_METHOD, &["Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into()])?;
        let get = || {
            let r = call(&c, "Execute", DISPATCH_METHOD, &[sql(q).as_str().into()])?;
            let r = IDispatch::try_from(&r)?;
            // 1つも無いときに GetString を呼ぶとエラーになる
            let end = bool::try_from(&call(&r, "EOF", DISPATCH_PROPERTYGET, &[])?)?;
            if end {
                return Ok(String::new());
            }
            let s = call(&r, "GetString", DISPATCH_METHOD, &[2.into(), 300.into(), "\t".into(), "\n".into(), "".into()])?;
            BSTR::try_from(&s).map(|s| s.to_string())
        };
        let s = get();
        let _ = call(&c, "Close", DISPATCH_METHOD, &[]);
        Ok(s?.lines().filter(|l| !l.is_empty()).map(Into::into).collect())
    }
}
fn index(q: &str) -> Vec<Hit> {
    let mut v = ask(q);
    // 日本語入力の切り替え忘れで打った言葉も、同じように聞く
    for o in guess::others(&norm(q)) {
        if v.len() >= MOST {
            break;
        }
        for h in ask(&o) {
            if !v.iter().any(|x| x.path == h.path) {
                v.push(h);
            }
        }
    }
    v.truncate(MOST);
    v
}
fn ask(q: &str) -> Vec<Hit> {
    let mut v: Vec<Hit> = paths(q).unwrap_or_default().into_iter().filter(|p| !dull(p)).take(60).filter_map(|p| {
        // もう消えたものは出さない
        let m = std::fs::metadata(&p).ok()?;
        hit(Path::new(&p), m.is_dir())
    }).collect();
    sort(&mut v, q);
    v.truncate(MOST);
    v
}

// ---- 自分で見て回る ----
fn roots() -> Vec<PathBuf> {
    let mut v = vec![];
    unsafe {
        for id in [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Videos, FOLDERID_Music] {
            if let Ok(p) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) {
                v.extend(p.to_string().ok().map(PathBuf::from));
                CoTaskMemFree(Some(p.0 as _));
            }
        }
        v.extend(std::env::var_os("USERPROFILE").map(PathBuf::from));
        // C以外の内蔵ドライブも。つなぎ直しで止まりうるネットワークは見ない
        for d in 'D'..='Z' {
            let d = format!("{d}:\\");
            if GetDriveTypeW(&HSTRING::from(&d)) == 3 {
                v.push(d.into());
            }
        }
    }
    v
}
fn walk(roots: Vec<PathBuf>, q: &str, slip: bool, v: &mut Vec<Hit>, most: Duration, go: &dyn Fn() -> bool) {
    let from = Instant::now();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut have: HashSet<String> = v.iter().map(|h| h.path.to_lowercase()).collect();
    let (mut more, mut other, mut like) = (vec![], vec![], vec![]);
    let mut line: VecDeque<PathBuf> = roots.into();
    let q = norm(q);
    let words: Vec<&str> = q.split_whitespace().collect();
    'all: while let Some(d) = line.pop_front() {
        // ピクチャなどは、ホームの中からもう一度たどり着く
        if !seen.insert(d.clone()) {
            continue;
        }
        let Ok(it) = std::fs::read_dir(&d) else { continue };
        for e in it.flatten() {
            if !go() || from.elapsed() > most {
                break 'all;
            }
            let (Ok(m), Ok(t)) = (e.metadata(), e.file_type()) else { continue };
            // 隠しファイルとシステムのもの
            if m.file_attributes() & 6 != 0 {
                continue;
            }
            let p = e.path();
            let text = p.display().to_string();
            if dull(&format!("{text}\\")) {
                continue;
            }
            let dir = m.is_dir();
            if dir && !t.is_symlink() && line.len() < 20000 {
                line.push_back(p.clone());
            }
            let n = norm(&e.file_name().to_string_lossy());
            if words.iter().all(|w| n.contains(w)) {
                if have.insert(text.to_lowercase()) {
                    more.extend(hit(&p, dir));
                    if more.len() >= 60 {
                        break 'all;
                    }
                }
            } else if other.len() < MOST && guess::file(&n, &q) {
                if have.insert(text.to_lowercase()) {
                    other.extend(hit(&p, dir));
                }
            } else if slip && like.len() < 60 && have.is_empty() {
                // ぴったりのものが1つも無いときだけ、近い名前を出す
                if let Some(k) = guess::near(&guess::Key { sound: guess::sound(&n), plain: n }, &q) {
                    like.extend(hit(&p, dir).map(|h| (k, h)));
                }
            }
        }
    }
    // 先に見せたものの順は変えず、後ろに足す
    sort(&mut more, &q);
    v.extend(more);
    v.extend(other);
    if v.is_empty() {
        like.sort_by_key(|(k, _)| *k);
        v.extend(like.into_iter().map(|(_, h)| h));
    }
    v.truncate(MOST);
}

/// すいすいの場所。入っていなければ None
pub fn suisui() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\Suisui\suisui.exe");
    p.is_file().then_some(p)
}
/// ファイルのある場所を開いて、選んだ状態で見せる
pub fn show(path: &str) {
    let path = path.to_string();
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        if suisui().is_some_and(|s| std::process::Command::new(s).arg(&path).spawn().is_ok()) {
            return;
        }
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    });
}
/// フォルダーを開く
pub fn enter(path: &str) {
    if !suisui().is_some_and(|s| std::process::Command::new(s).arg(path).spawn().is_ok()) {
        super::apps::open(path);
    }
}
/// 件数を限らずに全部探す
pub fn all(q: &str) -> bool {
    let (Some(s), Some(home)) = (suisui(), std::env::var_os("USERPROFILE")) else { return false };
    std::process::Command::new(s).arg(home).arg("--find").arg(q).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sql_is_safe() {
        let s = sql("it's 50%_[x]");
        assert!(s.contains("LIKE '%it''s%'") && s.contains("LIKE '%50[%][_][[]x]%'"), "{s}");
    }
    #[test]
    fn worth_it() {
        assert!(!worth("a") && !worth(" ") && worth("ab") && worth("猫"));
        assert!(matches("カット01_Final.blend", "かっと final") && !matches("カット.blend", "final"));
    }
    #[test]
    fn finds_by_walking() {
        let d = PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(format!("nagisa-find-{}", std::process::id()));
        std::fs::create_dir_all(d.join("深い/もっと")).unwrap();
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        for f in ["深い/もっと/ネコ1.txt", "ねこ2.txt", "node_modules/ねこ3.txt", "犬.txt", "黒ねこ.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let find = |go: bool| {
            let mut v = vec![];
            walk(vec![d.clone()], "ねこ", true, &mut v, Duration::from_secs(5), &|| go);
            v.iter().map(|h| h.name.clone()).collect::<Vec<_>>()
        };
        let got = find(true);
        assert!(find(false).is_empty());
        let names = |q: &str, slip: bool| {
            let mut v = vec![];
            walk(vec![d.clone()], q, slip, &mut v, Duration::from_secs(5), &|| true);
            v.iter().map(|h| h.name.clone()).collect::<Vec<_>>()
        };
        std::fs::write(d.join("claude_memo.txt"), "x").unwrap();
        println!("neko: {:?} / cぁうで: {:?} / cluade: {:?}", names("neko", true), names("cぁうで", true), names("cluade", true));
        assert_eq!(names("neko", false).len(), 3);
        assert_eq!(names("cぁうで", false), ["claude_memo.txt"]);
        assert_eq!(names("cluade", true), ["claude_memo.txt"]);
        assert!(names("cluade", false).is_empty());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[2], "黒ねこ.txt");
    }
    /// 索引は、動いていないPCでもエラーを返すだけで、止まったり落ちたりしない
    #[test]
    fn index_answers() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let t = Instant::now();
        println!("索引: {:?} / {:?}", paths("readme").map(|v| (v.len(), v.first().cloned())), t.elapsed());
        println!("0件: {:?}", paths("zzqqxxnotfound"));
        if std::env::var_os("INDEX").is_some() {
            // 記号の入った名前。索引に入っているもので確かめる
            let v = paths("_").unwrap();
            println!("_: {} {:?}", v.len(), v.first());
            assert!(!v.is_empty() && v.iter().all(|p| p.rsplit('\\').next().unwrap().contains('_')), "{v:?}");
            assert!(paths("it's 50% [x]").is_ok());
            println!("2語: {:?}", paths("md readme").map(|v| v.len()));
            let d = PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join("Documents");
            let _ = std::fs::create_dir_all(&d);
            std::fs::write(d.join("索引の 'てすと' 50%.txt"), "x").unwrap();
            let t = Instant::now();
            while paths("てすと").unwrap().is_empty() && t.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_secs(1));
            }
            let t = Instant::now();
            println!("カタカナで: {:?} {:?}", index("テスト").len(), t.elapsed());
            println!("ローマ字で: {:?}", index("tesuto"));
            assert!(!index("tesuto").is_empty());
            println!("記号なしで: {:?}", paths("てすと"));
            println!("索引に入るまで: {:?}", t.elapsed());
            let t = Instant::now();
            println!("索引から: {:?} / {:?}", index("'てすと' 50%"), t.elapsed());
        }
    }
}
