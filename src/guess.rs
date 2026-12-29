//! 打ちたかった言葉を読み取る。
//! - 日本語入力のままでも、英語のままでも当てる（memo → メモ帳、cぁうで → Claude）
//! - 打ち間違いを1、2文字まで許す（cluade → Claude）
//!
//! どちらも「音の形」にそろえて比べる。小文字、半角、カタカナにそろえた文字列（apps::norm）を受け取る。

/// 漢字の読みと、別の呼び名。長いものから順に当てる
const READ: &[(&str, &str)] = &[
    ("コマンド プロンプト", "コマンドプロンプト cmd"), ("コマンドプロンプト", "コマンドプロンプト cmd"),
    ("コントロール パネル", "コントロールパネル control"), ("コントロールパネル", "コントロールパネル control"),
    ("タスク マネージャー", "タスクマネージャー taskmgr"), ("タスクマネージャー", "タスクマネージャー taskmgr"),
    ("エクスプローラー", "エクスプローラー explorer"), ("ワードパッド", "ワードパッド wordpad"), ("ペイント", "ペイント paint"),
    ("ターミナル", "ターミナル terminal"), ("カメラ", "カメラ camera"), ("フォト", "フォト photo"), ("ストア", "ストア store"),
    ("レジストリ エディター", "レジストリエディター regedit"), ("リモート デスクトップ接続", "リモートデスクトップセツゾク mstsc"),
    ("visual studio code", "visual studio code vscode"),
    ("メモ帳", "メモチョウ notepad"), ("電卓", "デンタク calc calculator"), ("設定", "セッテイ settings"), ("付箋", "フセン sticky"),
    ("切り取り領域とスケッチ", "キリトリリョウイキトスケッチ snipping"), ("文字コード表", "モジコードヒョウ charmap"), ("拡大鏡", "カクダイキョウ magnify"),
    ("天気", "テンキ weather"), ("地図", "チズ maps"), ("時計", "トケイ clock"), ("予定表", "ヨテイヒョウ calendar"), ("音楽", "オンガク music"),
    ("映画", "エイガ"), ("動画", "ドウガ"), ("画像", "ガゾウ"), ("写真", "シャシン"), ("映像", "エイゾウ"), ("音声", "オンセイ"), ("録音", "ロクオン"), ("録画", "ロクガ"),
    ("画面", "ガメン"), ("画質", "ガシツ"), ("音量", "オンリョウ"), ("音", "オト"), ("再生", "サイセイ"), ("編集", "ヘンシュウ"), ("変換", "ヘンカン"), ("作成", "サクセイ"), ("制作", "セイサク"),
    ("日本語", "ニホンゴ"), ("英語", "エイゴ"), ("言語", "ゲンゴ"), ("辞書", "ジショ"), ("辞典", "ジテン"), ("翻訳", "ホンヤク"), ("入力", "ニュウリョク"), ("出力", "シュツリョク"), ("印刷", "インサツ"),
    ("手書き", "テガキ"), ("文字", "モジ"), ("文書", "ブンショ"), ("書類", "ショルイ"), ("資料", "シリョウ"), ("課題", "カダイ"), ("提出", "テイシュツ"), ("授業", "ジュギョウ"), ("大学", "ダイガク"),
    ("検索", "ケンサク"), ("管理", "カンリ"), ("情報", "ジョウホウ"), ("構成", "コウセイ"), ("環境", "カンキョウ"), ("診断", "シンダン"), ("回復", "カイフク"), ("復元", "フクゲン"), ("復旧", "フッキュウ"),
    ("更新", "コウシン"), ("削除", "サクジョ"), ("追加", "ツイカ"), ("接続", "セツゾク"), ("共有", "キョウユウ"), ("同期", "ドウキ"), ("保存", "ホゾン"), ("圧縮", "アッシュク"), ("解凍", "カイトウ"), ("展開", "テンカイ"),
    ("起動", "キドウ"), ("終了", "シュウリョウ"), ("実行", "ジッコウ"), ("開発", "カイハツ"), ("者用", "シャヨウ"), ("用", "ヨウ"), ("監視", "カンシ"), ("機能", "キノウ"), ("操作", "ソウサ"), ("説明書", "セツメイショ"), ("説明", "セツメイ"),
    ("詳細", "ショウサイ"), ("高度", "コウド"), ("最適化", "サイテキカ"), ("初期", "ショキ"), ("問題", "モンダイ"), ("記録", "キロク"), ("電話", "デンワ"), ("連絡先", "レンラクサキ"), ("連携", "レンケイ"), ("家族", "カゾク"),
    ("新しい", "アタラシイ"), ("練習", "レンシュウ"), ("素材", "ソザイ"), ("背景", "ハイケイ"), ("絵", "エ"), ("楽譜", "ガクフ"), ("計算", "ケイサン"), ("表示", "ヒョウジ"), ("一覧", "イチラン"),
];
/// カタカナ1、2文字と、Windowsの日本語入力での打ち方
const KANA: &[(&str, &str)] = &[
    ("ウァ", "wha"), ("ウィ", "wi"), ("ウェ", "we"), ("ウォ", "who"), ("ヴァ", "va"), ("ヴィ", "vi"), ("ヴェ", "ve"), ("ヴォ", "vo"), ("ヴ", "vu"),
    ("キャ", "kya"), ("キュ", "kyu"), ("キョ", "kyo"), ("ギャ", "gya"), ("ギュ", "gyu"), ("ギョ", "gyo"), ("シャ", "sya"), ("シュ", "syu"), ("ショ", "syo"), ("シェ", "sye"),
    ("ジャ", "zya"), ("ジュ", "zyu"), ("ジョ", "zyo"), ("ジェ", "zye"), ("チャ", "tya"), ("チュ", "tyu"), ("チョ", "tyo"), ("チェ", "tye"),
    ("ニャ", "nya"), ("ニュ", "nyu"), ("ニョ", "nyo"), ("ヒャ", "hya"), ("ヒュ", "hyu"), ("ヒョ", "hyo"), ("ビャ", "bya"), ("ビュ", "byu"), ("ビョ", "byo"),
    ("ピャ", "pya"), ("ピュ", "pyu"), ("ピョ", "pyo"), ("ミャ", "mya"), ("ミュ", "myu"), ("ミョ", "myo"), ("リャ", "rya"), ("リュ", "ryu"), ("リョ", "ryo"),
    ("テャ", "tha"), ("ティ", "thi"), ("テュ", "thu"), ("テェ", "the"), ("テョ", "tho"), ("デャ", "dha"), ("ディ", "dhi"), ("デュ", "dhu"), ("デェ", "dhe"), ("デョ", "dho"),
    ("トァ", "twa"), ("トィ", "twi"), ("トゥ", "twu"), ("トェ", "twe"), ("トォ", "two"), ("ドゥ", "dwu"), ("ツァ", "tsa"), ("ツィ", "tsi"), ("ツェ", "tse"), ("ツォ", "tso"),
    ("ファ", "fa"), ("フィ", "fi"), ("フェ", "fe"), ("フォ", "fo"), ("フャ", "fya"), ("フュ", "fyu"), ("フョ", "fyo"), ("クァ", "qa"), ("クィ", "qi"), ("クェ", "qe"), ("クォ", "qo"), ("グァ", "gwa"),
    ("ア", "a"), ("イ", "i"), ("ウ", "u"), ("エ", "e"), ("オ", "o"), ("カ", "ka"), ("キ", "ki"), ("ク", "ku"), ("ケ", "ke"), ("コ", "ko"), ("ガ", "ga"), ("ギ", "gi"), ("グ", "gu"), ("ゲ", "ge"), ("ゴ", "go"),
    ("サ", "sa"), ("シ", "si"), ("ス", "su"), ("セ", "se"), ("ソ", "so"), ("ザ", "za"), ("ジ", "zi"), ("ズ", "zu"), ("ゼ", "ze"), ("ゾ", "zo"), ("タ", "ta"), ("チ", "ti"), ("ツ", "tu"), ("テ", "te"), ("ト", "to"),
    ("ダ", "da"), ("ヂ", "di"), ("ヅ", "du"), ("デ", "de"), ("ド", "do"), ("ナ", "na"), ("ニ", "ni"), ("ヌ", "nu"), ("ネ", "ne"), ("ノ", "no"), ("ハ", "ha"), ("ヒ", "hi"), ("フ", "fu"), ("ヘ", "he"), ("ホ", "ho"),
    ("バ", "ba"), ("ビ", "bi"), ("ブ", "bu"), ("ベ", "be"), ("ボ", "bo"), ("パ", "pa"), ("ピ", "pi"), ("プ", "pu"), ("ペ", "pe"), ("ポ", "po"), ("マ", "ma"), ("ミ", "mi"), ("ム", "mu"), ("メ", "me"), ("モ", "mo"),
    ("ヤ", "ya"), ("ユ", "yu"), ("ヨ", "yo"), ("ラ", "ra"), ("リ", "ri"), ("ル", "ru"), ("レ", "re"), ("ロ", "ro"), ("ワ", "wa"), ("ヲ", "wo"), ("ン", "n"),
    ("ァ", "la"), ("ィ", "li"), ("ゥ", "lu"), ("ェ", "le"), ("ォ", "lo"), ("ャ", "lya"), ("ュ", "lyu"), ("ョ", "lyo"), ("ッ", ""), ("ー", ""),
];

/// カタカナを、打つときのローマ字に。ほかの文字はそのまま
fn roman(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some((k, r)) = KANA.iter().find(|(k, _)| rest.starts_with(k)) {
            out += r;
            rest = &rest[k.len()..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}
fn once(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        // 重なった文字は1つに（っ、ん、のばす音の打ち方の違いをなくす）。数字はそのまま
        if !(c.is_ascii_alphabetic() && out.ends_with(c)) {
            out.push(c);
        }
    }
    out
}
/// 音の形。つづりの流儀（shi と si、c と k など）の違いをなくす
pub fn sound(s: &str) -> String {
    let mut t = once(&roman(s));
    for (a, b) in [("tch", "ch"), ("sh", "sy"), ("ch", "ty"), ("j", "zy"), ("syi", "si"), ("tyi", "ti"), ("zyi", "zi"), ("zyy", "zy"), ("tsu", "tu"), ("hu", "fu"), ("thi", "ti"), ("dhi", "di"), ("twu", "tu"), ("dwu", "du"), ("ce", "se"), ("ci", "si"), ("c", "k"), ("q", "k"), ("ou", "o")] {
        t = t.replace(a, b);
    }
    once(&t)
}

/// 探される側。名前ごとに1度だけ作る
pub struct Key {
    /// 書いてあるとおりの名前
    pub plain: String,
    /// 音の形。別の呼び名も後ろに付く
    pub sound: String,
}
fn part(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | '（' | '）' | '「' | '」' | '・' | '/')
}
pub fn key(plain: String) -> Key {
    let mut s = String::new();
    let mut more = String::new();
    let mut rest = plain.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some((w, r)) = READ.iter().find(|(w, _)| rest.starts_with(w)) {
            // 別の呼び名は、名前の途中に入れずに後ろへ
            let (r, names) = if *w == "visual studio code" { (*w, "vscode") } else { r.split_once(' ').unwrap_or((r, "")) };
            s += r;
            if !names.is_empty() {
                more += " ";
                more += names;
            }
            rest = &rest[w.len()..];
        } else {
            s.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    Key { sound: sound(&(s + &more)), plain }
}
/// 打った言葉の音の形。打ちかけの c と ts は、つづきが2通りある
fn asked(q: &str) -> Vec<String> {
    let s = sound(q);
    let mut v = vec![];
    if s.len() > 2 && q.ends_with('c') {
        v.push(s[..s.len() - 1].to_string() + "t");
    }
    if s.len() > 3 && q.ends_with("ts") {
        v.push(s[..s.len() - 1].to_string());
    }
    v.insert(0, s);
    v
}
/// 単語の頭から、最後までをつなげたもの
fn tails(s: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(0).chain(s.char_indices().filter(|(_, c)| part(*c)).map(|(i, c)| i + c.len_utf8())).map(|i| s[i..].chars().filter(|c| !part(*c)).collect::<String>()).filter(|t| !t.is_empty())
}
fn packed(s: &str) -> String {
    s.chars().filter(|c| !part(*c)).collect()
}

/// そのままの文字で合うか。小さいほど良い（名前の頭、単語の頭、途中）
pub fn plain(k: &str, q: &str) -> Option<usize> {
    let mut w = q.split_whitespace();
    let first = w.next()?;
    if !k.contains(first) || !w.all(|w| k.contains(w)) {
        return None;
    }
    Some(if k.starts_with(first) { 0 } else if k.split([' ', '-', '_']).any(|p| p.starts_with(first)) { 1 } else { 2 })
}
/// 音で合うか
pub fn heard(k: &str, q: &str) -> Option<usize> {
    let q0 = q.trim();
    asked(q).iter().filter_map(|q| {
        let p = packed(q);
        // q だけでは、か行の全部に合ってしまう
        if p.is_empty() || q0 == "q" {
            return None;
        }
        if let Some(i) = tails(k).position(|t| t.starts_with(&p)) {
            return Some(if i == 0 { 3 } else { 4 });
        }
        // 途中で合うのは、ある程度長いときだけ
        (p.chars().count() > 3 && q.split_whitespace().all(|w| k.contains(w))).then_some(5)
    }).min()
}
/// 打ち間違いとして近いか。違う文字の数を返す。つづりのままと、音の形の、近いほう
pub fn near(k: &Key, q: &str) -> Option<usize> {
    [close(&k.plain, q), close(&k.sound, &sound(q))].into_iter().flatten().min()
}
fn close(k: &str, q: &str) -> Option<usize> {
    let q: Vec<char> = packed(q).chars().collect();
    let n = q.len();
    let most = match n { 0..=3 => return None, 4..=7 => 1, _ => 2 };
    tails(k).filter_map(|t| {
        let t: Vec<char> = t.chars().take(n + most).collect();
        // 最初の文字は合っていることが多い。違うのは、最初の2文字が入れ替わったときだけ許す
        let head = t[0] == q[0] || (t.len() > 1 && t[0] == q[1] && t[1] == q[0]);
        (head && t.len() + most >= n).then(|| far(&q, &t)).filter(|d| *d <= most)
    }).min()
}
/// q を、t の頭のどこかまでに直すのに要る手数（足す、消す、変える、となりと入れ替える）
fn far(q: &[char], t: &[char]) -> usize {
    let w = t.len() + 1;
    let mut d = vec![0; (q.len() + 1) * w];
    for j in 0..w {
        d[j] = j;
    }
    for i in 1..=q.len() {
        d[i * w] = i;
        for j in 1..w {
            let same = q[i - 1] == t[j - 1];
            let mut x = (d[(i - 1) * w + j] + 1).min(d[i * w + j - 1] + 1).min(d[(i - 1) * w + j - 1] + usize::from(!same));
            if i > 1 && j > 1 && q[i - 1] == t[j - 2] && q[i - 2] == t[j - 1] {
                x = x.min(d[(i - 2) * w + j - 2] + 1);
            }
            d[i * w + j] = x;
        }
    }
    *d[q.len() * w..].iter().min().unwrap()
}

/// 合うアプリの番号を良い順に。後ろの値は、打ち間違いとみて当てたものか
pub fn apps(keys: &[Key], q: &str) -> (Vec<usize>, bool) {
    if q.trim().is_empty() {
        return (vec![], false);
    }
    let pick = |f: &dyn Fn(&Key) -> Option<usize>| {
        let mut v: Vec<(usize, usize, usize)> = keys.iter().enumerate().filter_map(|(i, k)| Some((f(k)?, k.plain.len(), i))).collect();
        v.sort();
        v.into_iter().map(|x| x.2).collect::<Vec<_>>()
    };
    let v = pick(&|k| plain(&k.plain, q).or_else(|| heard(&k.sound, q)));
    if !v.is_empty() {
        return (v, false);
    }
    let v = pick(&|k| near(k, q));
    let guess = !v.is_empty();
    (v, guess)
}

/// ファイルの名前が、別の打ち方として合うか（メモ.txt と memo）
pub fn file(name: &str, q: &str) -> bool {
    let (k, q) = (key(name.to_string()).sound, sound(q));
    q.len() > 2 && q.split_whitespace().all(|w| k.contains(w)) && q.split_whitespace().next().is_some()
}

/// Windowsの索引に聞くための、別の打ち方。英字ならかな、かなならローマ字。
/// 索引はひらがなとカタカナを区別するので、両方を並べる
pub fn others(q: &str) -> Vec<String> {
    let both = |k: String| {
        let h: String = k.chars().map(|c| if ('ァ'..='ヶ').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect();
        [k, h]
    };
    if !q.chars().any(|c| ('ァ'..='ヶ').contains(&c)) {
        return kana(q).map(both).into_iter().flatten().collect();
    }
    let mut v = vec![];
    let r = roman(q);
    if r.is_ascii() {
        // コ は、co とも ko とも打つ
        let c = r.replace('k', "c");
        if c != r {
            v.push(c);
        }
        v.push(r);
    }
    v.extend(both(q.to_string()));
    v
}
/// ローマ字だけでできていれば、カタカナに
fn kana(q: &str) -> Option<String> {
    let mut s = q.to_string();
    for (a, b) in [("tch", "cch"), ("shi", "si"), ("sh", "sy"), ("cch", "tty"), ("ch", "ty"), ("tyi", "ti"), ("tsu", "tu"), ("ji", "zi"), ("j", "zy"), ("zyy", "zy"), ("hu", "fu")] {
        s = s.replace(a, b);
    }
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(c) = rest.chars().next() {
        let next = rest[c.len_utf8()..].chars().next();
        if c == 'n' && !next.is_some_and(|c| "aiueoy".contains(c)) {
            out += "ン";
            rest = &rest[if next == Some('n') && !rest[2..].starts_with(['a', 'i', 'u', 'e', 'o', 'y']) { 2 } else { 1 }..];
        } else if next == Some(c) && c.is_ascii_alphabetic() && !"aiueo".contains(c) {
            out += "ッ";
            rest = &rest[1..];
        } else if let Some((k, r)) = KANA.iter().filter(|(_, r)| !r.is_empty() && !r.starts_with('l') && rest.starts_with(r)).max_by_key(|(_, r)| r.len()) {
            out += k;
            rest = &rest[r.len()..];
        } else if c == '-' || c == ' ' || c.is_ascii_digit() {
            out.push(if c == '-' { 'ー' } else { c });
            rest = &rest[1..];
        } else {
            return None;
        }
    }
    out.chars().any(|c| !c.is_ascii()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const APPS: &[&str] = &["メモ帳", "電卓", "設定", "ペイント", "付箋", "claude", "google chrome", "discord", "steam", "blender 5.1", "visual studio code", "visual studio 2022", "microsoft edge", "コマンド プロンプト", "エクスプローラー", "vivaldi", "spotify", "obs studio", "adobe photoshop 2026", "firefox", "excel", "word", "タスク マネージャー", "画面の録画", "memory cleaner", "コントロール パネル", "unity hub", "python 3.13", "microsoft teams", "powerpoint", "外付けssdの管理", "クリップスタジオ", "windows セキュリティ"];
    fn norm(s: &str) -> String {
        s.chars().map(|c| if ('ぁ'..='ゖ').contains(&c) { char::from_u32(c as u32 + 0x60).unwrap() } else { c }).collect::<String>().to_lowercase()
    }
    fn find(q: &str) -> (Vec<&'static str>, bool) {
        let k: Vec<Key> = APPS.iter().map(|a| key(a.to_string())).collect();
        let (v, g) = apps(&k, &norm(q));
        (v.into_iter().map(|i| APPS[i]).collect(), g)
    }
    /// 打ったものと、一番上に来てほしいもの
    fn first(list: &[(&str, &str)], guess: bool) {
        let bad: Vec<_> = list.iter().filter(|(q, want)| { let (v, g) = find(q); v.first() != Some(want) || g != guess }).map(|(q, w)| (q, w, find(q))).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
    #[test]
    fn typed_in_english() {
        first(&[("memochou", "メモ帳"), ("memotyou", "メモ帳"), ("memocho", "メモ帳"), ("memoc", "メモ帳"), ("dentaku", "電卓"), ("denntaku", "電卓"), ("den", "電卓"), ("settei", "設定"), ("setei", "設定"), ("peinto", "ペイント"), ("fusen", "付箋"), ("husenn", "付箋"),
            ("komando", "コマンド プロンプト"), ("puronputo", "コマンド プロンプト"), ("cmd", "コマンド プロンプト"), ("ekusupurora-", "エクスプローラー"), ("tasukumane", "タスク マネージャー"), ("gamen", "画面の録画"), ("rokuga", "画面の録画"), ("notepad", "メモ帳"), ("calc", "電卓"), ("vscode", "visual studio code"),
            ("kurippu", "クリップスタジオ"), ("sekyuriti", "windows セキュリティ"), ("sekyurithi", "windows セキュリティ"), ("settings", "設定")], false);
        // 英語の名前がそのまま合うものが先で、読みで合うものもすぐ下に出る
        assert_eq!(find("memo").0, ["memory cleaner", "メモ帳"]);
    }
    #[test]
    fn typed_in_japanese() {
        first(&[("cぁうで", "claude"), ("cぁう", "claude"), ("ぢsこrd", "discord"), ("sてあm", "steam"), ("bぇんでr", "blender 5.1")], false);
        let l = [("chろめ", "google chrome"), ("ごおgぇ", "google chrome"), ("えdげ", "microsoft edge"), ("ヴぃヴぁlぢ", "vivaldi"), ("sぽちfy", "spotify"), ("pほとsほp", "adobe photoshop 2026"), ("ふぃれふぉx", "firefox"), ("えxせl", "excel"), ("をrd", "word"), ("うにty", "unity hub"), ("てあms", "microsoft teams"), ("でんたく", "電卓"), ("せってい", "設定"), ("vsこで", "visual studio code"), ("ぽうぇrぽいんt", "powerpoint")];
        first(&l, false);
    }
    #[test]
    fn slips() {
        first(&[("cluade", "claude"), ("claudw", "claude"), ("cladue", "claude"), ("lcaude", "claude"), ("claide", "claude"), ("chorme", "google chrome"), ("crhome", "google chrome"), ("dsicord", "discord"), ("discrod", "discord"), ("stema", "steam"), ("belnder", "blender 5.1"), ("blneder", "blender 5.1"), ("memotuou", "メモ帳"), ("detnaku", "電卓"), ("setteo", "設定"),
            ("photohsop", "adobe photoshop 2026"), ("phtoohsop", "adobe photoshop 2026"), ("visual stduio code", "visual studio code"), ("spotfiy", "spotify"), ("cぅあで", "claude"), ("wrod", "word"), ("firefix", "firefox")], true);
    }
    #[test]
    fn not_everything() {
        for q in ["zzzz", "xyz", "天ぷら", "ab", "minecraft", "q", "genshin", "!!", "-", "🎮", "名古屋"] {
            assert!(find(q).0.is_empty(), "{q}: {:?}", find(q));
        }
        // 当たっているときは、近いだけのものを混ぜない
        assert_eq!(find("claude"), (vec!["claude"], false));
    }
    #[test]
    fn odd_input() {
        let k: Vec<Key> = ["", " ", "ッ", "ー", "é😀", "ンン"].iter().map(|s| key(s.to_string())).collect();
        for q in ["", " ", "ッ", "éc", "cc", "cts", "ットts", "ァァc", "👨‍👩‍👧ts", "ンンン", "c", "ts", "aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "nn", "n"] {
            apps(&k, q);
            others(q);
        }
    }
    #[test]
    fn other_ways() {
        assert_eq!(others("memo"), ["メモ", "めも"]);
        assert!(file("日本語テスト.txt", "nihongotesuto") && file("課題_最終.docx", "kadai") && file("claude.md", "cァウデ") && !file("課題.docx", "memo") && !file("a", " "));
        assert_eq!(others("shiryou"), ["シリョウ", "しりょう"]);
        assert_eq!(others("kannji"), ["カンジ", "かんじ"]);
        assert_eq!(others("konnnichiha"), ["コンニチハ", "こんにちは"]);
        assert_eq!(others("matcha"), ["マッチャ", "まっちゃ"]);
        assert_eq!(others("cァウデ"), ["claude", "cァウデ", "cぁうで"]);
        assert_eq!(others("コデ"), ["code", "kode", "コデ", "こで"]);
        assert!(others("blender").is_empty() && others("猫").is_empty());
    }
}
