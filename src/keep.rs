//! アイコンの番人の「判断」だけの部分。Windowsには触らないので、いろいろな場面を単体で試せる。
//!
//! 困りごと: スリープなどで画面の接続が切れると、Windowsはそこにあったアイコンをメイン画面に
//! 避難させ、画面が戻っても元に戻さない。
//! やること: 画面の組み合わせごとに並びを覚えておき、同じ組み合わせに戻ったら、並びも戻す。
//! 気をつけること: 避難したあとの崩れた並びを「正しい並び」として覚えてしまわない。

/// 名前と、場所
pub type Spot = (String, i32, i32);

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Nothing,
    /// 今の並びを書き残す
    Save,
    /// このアイコンたちを動かす
    Restore(Vec<Spot>),
}

/// 画面が落ち着くまで待つ秒数
const CALM: f64 = 4.0;
/// 画面が変わってから、並びを覚え直さない秒数
const DOUBT: f64 = 60.0;
/// 急にメインへ集まったときに、本人がやったと認めるまでの秒数
const TRUST: f64 = 600.0;

#[derive(Default)]
pub struct Keeper {
    /// 画面の組み合わせごとの、覚えた並び
    pub saved: Vec<(String, Vec<Spot>)>,
    key: String,
    stirred: f64,
    check: bool,
    tries: u32,
    odd: Option<f64>,
}

impl Keeper {
    /// 画面が変わった、スリープから戻った、など
    pub fn stir(&mut self, now: f64) {
        self.stirred = now;
        self.check = true;
        self.tries = 0;
        self.odd = None;
    }
    pub fn known(&self, key: &str) -> Option<&Vec<Spot>> {
        self.saved.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn remember(&mut self, key: &str, items: &[Spot]) {
        self.saved.retain(|(k, _)| k != key);
        self.saved.insert(0, (key.into(), items.to_vec()));
        // 昔の画面の組み合わせは、8つまで
        self.saved.truncate(8);
        self.odd = None;
    }
    /// 覚えた場所からずれているもの。新しくできたファイルや、消えたファイルは気にしない
    pub fn off(&self, key: &str, items: &[Spot]) -> Vec<Spot> {
        let Some(s) = self.known(key) else { return vec![] };
        s.iter().filter(|a| items.iter().any(|b| b.0 == a.0 && ((b.1 - a.1).abs() > 2 || (b.2 - a.2).abs() > 2))).cloned().collect()
    }
    /// ほかの画面にあったはずのアイコンが、まとめてメインに来ている
    fn herded(&self, key: &str, items: &[Spot], main: impl Fn(i32, i32) -> bool) -> bool {
        let Some(s) = self.known(key) else { return false };
        let (mut out, mut came) = (0, 0);
        for a in s.iter().filter(|a| !main(a.1, a.2)) {
            if let Some(b) = items.iter().find(|b| b.0 == a.0) {
                out += 1;
                came += main(b.1, b.2) as usize;
            }
        }
        came >= 2 && came * 2 >= out || came == 1 && out == 1
    }
    /// 数秒ごとに呼ぶ。
    pub fn step(&mut self, now: f64, key: &str, items: &[Spot], main: impl Fn(i32, i32) -> bool) -> Act {
        if key != self.key {
            self.key = key.into();
            self.stir(now);
        }
        // エクスプローラーの起動中などで、何も読めなかったとき
        if items.is_empty() || now - self.stirred < CALM {
            return Act::Nothing;
        }
        let herded = self.herded(key, items, &main);
        if now - self.stirred < DOUBT && herded {
            // 画面が戻ってしばらくしてから、遅れて動かされることもある
            self.check = true;
        }
        if self.check {
            let off = self.off(key, items);
            if !off.is_empty() && self.tries < 6 {
                self.tries += 1;
                return Act::Restore(off);
            }
            self.check = false;
        }
        if now - self.stirred < DOUBT || self.known(key).is_some_and(|s| s.as_slice() == items) {
            return Act::Nothing;
        }
        if herded && now - *self.odd.get_or_insert(now) < TRUST {
            return Act::Nothing;
        }
        Act::Save
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const THREE: &str = "three";
    fn main(x: i32, _: i32) -> bool {
        (0..2560).contains(&x)
    }
    fn good() -> Vec<Spot> {
        (0..12).map(|i| (format!("f{i}"), -1900 + i * 76, 40)).chain([("ごみ箱".into(), 20, 20)]).collect()
    }
    fn herd() -> Vec<Spot> {
        good().into_iter().enumerate().map(|(i, (n, ..))| (n, 20 + (i as i32 / 9) * 76, 20 + (i as i32 % 9) * 100)).collect()
    }
    fn ready() -> (Keeper, f64) {
        let mut k = Keeper::default();
        assert_eq!(k.step(0.0, THREE, &good(), main), Act::Nothing);
        assert_eq!(k.step(30.0, THREE, &good(), main), Act::Nothing);
        assert_eq!(k.step(70.0, THREE, &good(), main), Act::Save);
        k.remember(THREE, &good());
        (k, 100.0)
    }
    fn restores(a: Act) -> usize {
        if let Act::Restore(v) = a { v.len() } else { panic!("{a:?}") }
    }
    #[test]
    fn sleep_and_wake() {
        let (mut k, t) = ready();
        // 画面が1枚になって、全部メインへ
        assert_eq!(k.step(t, "one", &herd(), main), Act::Nothing);
        assert_eq!(k.step(t + 5.0, "one", &herd(), main), Act::Nothing);
        // 戻ってきた。落ち着くまで待ってから戻す
        assert_eq!(k.step(t + 9.0, THREE, &herd(), main), Act::Nothing);
        assert!(restores(k.step(t + 14.0, THREE, &herd(), main)) >= 12);
        assert_eq!(k.step(t + 16.0, THREE, &good(), main), Act::Nothing);
        // 遅れてもう一度動かされても戻す
        assert!(restores(k.step(t + 30.0, THREE, &herd(), main)) >= 12);
        assert_eq!(k.known(THREE).unwrap(), &good());
    }
    #[test]
    fn woke_without_any_notice() {
        // 眠っている間に切れて戻ったので、組み合わせは同じまま。崩れた並びを覚えてはいけない
        let (mut k, t) = ready();
        for i in 0..50 {
            assert_eq!(k.step(t + i as f64 * 10.0, THREE, &herd(), main), Act::Nothing);
        }
        k.stir(t + 600.0);
        assert!(restores(k.step(t + 606.0, THREE, &herd(), main)) >= 12);
    }
    #[test]
    fn long_time_with_one_screen() {
        let (mut k, t) = ready();
        assert_eq!(k.step(t, "one", &herd(), main), Act::Nothing);
        assert_eq!(k.step(t + 3600.0, "one", &herd(), main), Act::Save);
        k.remember("one", &herd());
        assert_eq!(k.step(t + 4000.0, THREE, &herd(), main), Act::Nothing);
        assert!(restores(k.step(t + 4005.0, THREE, &herd(), main)) >= 12);
    }
    #[test]
    fn my_own_moves_are_kept() {
        let (mut k, t) = ready();
        let mut v = good();
        v[3].1 = -500;
        v.push(("新しい".into(), 300, 300));
        assert_eq!(k.step(t, THREE, &v, main), Act::Save);
        k.remember(THREE, &v);
        // 自分で全部メインに集めたときも、10分たてば認める
        assert_eq!(k.step(t + 10.0, THREE, &herd(), main), Act::Nothing);
        assert_eq!(k.step(t + 700.0, THREE, &herd(), main), Act::Save);
    }
    #[test]
    fn gives_up_quietly() {
        // 自動整列などで動かせなくても、いつまでも繰り返さない
        let (mut k, t) = ready();
        k.stir(t);
        let mut n = 0;
        for i in 0..100 {
            n += matches!(k.step(t + 5.0 + i as f64 * 2.0, THREE, &herd(), main), Act::Restore(_)) as u32;
        }
        assert_eq!(n, 6);
        // 何も読めないときは、何もしない
        assert_eq!(k.step(t + 9000.0, THREE, &[], main), Act::Nothing);
    }
}
