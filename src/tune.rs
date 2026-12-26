//! 再生中の曲や動画のうち、「どれを、いつ出すか」の判断だけの部分。Windowsには触らない。
//!
//! 困りごと: YouTubeのサムネにカーソルを乗せると、試し再生がふつうの再生と同じように知らされる。
//! やること: ブラウザーの再生は、少し続いてから載せる。続かなかったものは、なかったことにする。

#[derive(Clone, PartialEq, Debug)]
pub struct Heard {
    /// どのアプリか
    pub from: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
}
impl Heard {
    fn same(&self, o: &Heard) -> bool {
        self.from == o.from && self.title == o.title && self.artist == o.artist
    }
    fn web(&self) -> bool {
        let f = self.from.to_lowercase();
        // 308046… は Firefox が名乗る番号
        ["chrome", "msedge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi", "arc", "browser"].iter().any(|b| f.contains(b))
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    /// 何番目のものを出すか。止まってしばらくたっていたら、小さくしておく
    This { at: usize, rest: bool },
    /// 今出しているものを、そのままにしておく
    Hold,
    Nothing,
}

/// ブラウザーの再生が、これだけ続いたら本物とみなす秒数
const REAL: f64 = 5.0;
/// 止まってから、小さくするまで
const REST: f64 = 8.0;
/// ブラウザーで止まったものを、しまうまで
const AWAY: f64 = 60.0;
/// 曲の変わり目などで、情報が一瞬消えるのを待つ
const GAP: f64 = 3.0;

#[derive(Default)]
pub struct Tune {
    shown: Option<Heard>,
    /// さっきまで出していたもの。また始まったら、待たずに出す
    last: Option<Heard>,
    next: Option<(Heard, f64)>,
    stopped: Option<f64>,
    /// なぎさのボタンで曲を送ったとき。この時刻までは待たずに切り替える
    asked: f64,
}
impl Tune {
    pub fn asked(&mut self, now: f64) {
        self.asked = now + 6.0;
    }
    /// ボタンを押した相手
    pub fn target(&self, all: &[Heard]) -> Option<usize> {
        let s = self.shown.as_ref()?;
        all.iter().position(|h| h.same(s)).or_else(|| all.iter().position(|h| h.from == s.from))
    }
    pub fn step(&mut self, now: f64, all: &[Heard]) -> Show {
        let here = self.shown.as_ref().and_then(|s| all.iter().position(|h| h.same(s)));
        if let Some(at) = here.filter(|&i| all[i].playing) {
            (self.next, self.stopped) = (None, None);
            return Show::This { at, rest: false };
        }
        if let Some(at) = all.iter().position(|h| h.playing) {
            let h = &all[at];
            let since = match &self.next {
                Some((n, t)) if n.same(h) => *t,
                _ => now,
            };
            self.next = Some((h.clone(), since));
            let again = self.last.as_ref().is_some_and(|l| l.same(h));
            let mine = self.shown.as_ref().is_none_or(|s| s.from == h.from);
            let wait = if again || now < self.asked { 0.0 } else if h.web() { REAL } else if mine { 0.0 } else { 1.5 };
            if now - since >= wait {
                self.shown = Some(h.clone());
                self.last = self.shown.clone();
                (self.next, self.stopped) = (None, None);
                return Show::This { at, rest: false };
            }
        } else {
            self.next = None;
        }
        let Some(s) = &self.shown else { return Show::Nothing };
        let quiet = now - *self.stopped.get_or_insert(now);
        match here {
            Some(_) if s.web() && quiet >= AWAY => {}
            Some(at) => return Show::This { at, rest: quiet >= REST },
            // 試し再生に情報を横取りされている間は、待ってから決める
            None if quiet < if self.next.is_some() { REAL + 1.0 } else { GAP } => return Show::Hold,
            None => {}
        }
        (self.shown, self.stopped) = (None, None);
        Show::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(from: &str, title: &str, playing: bool) -> Heard {
        Heard { from: from.into(), title: title.into(), artist: "a".into(), playing }
    }
    const ON: Show = Show::This { at: 0, rest: false };
    /// 0.8秒ごとに、しばらく同じ状態を続ける
    fn run(t: &mut Tune, now: &mut f64, secs: f64, all: &[Heard]) -> Vec<Show> {
        let end = *now + secs;
        let mut v = vec![];
        while *now < end {
            v.push(t.step(*now, all));
            *now += 0.8;
        }
        v
    }
    #[test]
    fn hovering_thumbnails_shows_nothing() {
        let (mut t, mut now) = (Tune::default(), 0.0);
        for i in 0..20 {
            let v = run(&mut t, &mut now, 3.0, &[h("Chrome", &format!("サムネ{i}"), true)]);
            assert!(v.iter().all(|s| *s == Show::Nothing));
            // 止まったまま残った情報も出さない
            assert!(run(&mut t, &mut now, 3.0, &[h("Chrome", &format!("サムネ{i}"), false)]).iter().all(|s| *s == Show::Nothing));
        }
    }
    #[test]
    fn hovering_does_not_disturb_music() {
        let (mut t, mut now) = (Tune::default(), 0.0);
        let song = h("Spotify.exe", "曲", true);
        assert_eq!(t.step(now, &[song.clone()]), ON);
        for i in 0..5 {
            let v = run(&mut t, &mut now, 30.0, &[h("Chrome", &format!("動画{i}"), true), song.clone()]);
            assert!(v.iter().all(|s| *s == Show::This { at: 1, rest: false }));
        }
    }
    #[test]
    fn hovering_while_a_video_plays_in_the_same_browser() {
        let (mut t, mut now) = (Tune::default(), 0.0);
        let video = [h("Chrome", "見ている動画", true)];
        assert_eq!(*run(&mut t, &mut now, 7.0, &video).last().unwrap(), ON);
        assert!(run(&mut t, &mut now, 3.0, &[h("Chrome", "サムネ", true)]).iter().all(|s| *s == Show::Hold));
        assert!(run(&mut t, &mut now, 3.0, &video).iter().all(|s| *s == ON));
    }
    #[test]
    fn real_video_then_pause() {
        let (mut t, mut now) = (Tune::default(), 0.0);
        let v = run(&mut t, &mut now, 8.0, &[h("Chrome", "動画", true)]);
        assert_eq!((v[0], *v.last().unwrap()), (Show::Nothing, ON));
        let stop = [h("Chrome", "動画", false)];
        let v = run(&mut t, &mut now, 70.0, &stop);
        assert_eq!((v[0], v[20], *v.last().unwrap()), (ON, Show::This { at: 0, rest: true }, Show::Nothing));
        // 続きを再生したら、すぐ出る
        assert_eq!(t.step(now, &[h("Chrome", "動画", true)]), ON);
    }
    #[test]
    fn songs_change_at_once() {
        let mut t = Tune::default();
        assert_eq!(t.step(0.0, &[h("Spotify.exe", "1", true)]), ON);
        assert_eq!(t.step(0.8, &[h("Spotify.exe", "2", true)]), ON);
        assert_eq!(t.step(1.6, &[]), Show::Hold);
        assert_eq!(t.step(2.4, &[h("Spotify.exe", "3", true)]), ON);
        t.step(3.0, &[]);
        assert_eq!(t.step(7.0, &[]), Show::Nothing);
    }
    #[test]
    fn next_button_is_quick_even_in_a_browser() {
        let (mut t, mut now) = (Tune::default(), 0.0);
        run(&mut t, &mut now, 7.0, &[h("Chrome", "1", true)]);
        assert_eq!(t.target(&[h("Spotify.exe", "x", false), h("Chrome", "1", true)]), Some(1));
        t.asked(now);
        assert_eq!(t.step(now, &[h("Chrome", "2", true)]), ON);
    }
}
