//! 絵を描く道具。CPUだけで描くので、グラフィックドライバーの調子に左右されない。
use crate::glass::Behind;
use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use std::collections::HashMap;
use tiny_skia::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ink(pub u8, pub u8, pub u8, pub f32);
impl Ink {
    pub fn a(self, a: f32) -> Ink {
        Ink(self.0, self.1, self.2, self.3 * a)
    }
    pub fn mix(self, o: Ink, t: f32) -> Ink {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Ink(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2), self.3 + (o.3 - self.3) * t)
    }
}

/// 左、上、幅、高さ
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Box4 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn b(x: f32, y: f32, w: f32, h: f32) -> Box4 {
    Box4 { x, y, w, h }
}
impl Box4 {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
    pub fn grow(&self, d: f32) -> Box4 {
        b(self.x - d, self.y - d, self.w + d * 2.0, self.h + d * 2.0)
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

type Key = (u8, u16, u16, u8);
struct Mask {
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    a: Vec<u8>,
}

/// 文字。最初のフォントにない字は、次のフォントから探す。
pub struct Type {
    fonts: Vec<FontRef<'static>>,
    /// 太字で最初に見るフォントの番号
    heavy: Vec<usize>,
    normal: Vec<usize>,
    cache: HashMap<Key, Mask>,
    /// 大きなカードの下地。毎回塗ると重いので、描いたものを取っておく
    plates: Vec<((u32, u32, [u8; 3], u32), Pixmap)>,
    /// ガラスにするときの、後ろの景色。ないときは、これまでどおり塗る
    pub behind: Option<Behind>,
    /// 描いたガラス。最後に使った順番も覚えておく
    panes: Vec<(PaneKey, u64, Pixmap)>,
    turn: u64,
    /// 後ろの窓を透かすところ。場所と、角の丸みと、濃さ（ピクセル）
    pub clear: Vec<(Box4, f32, f32)>,
}
type PaneKey = ((u64, [u8; 3], u8), [i32; 4], [u8; 4], bool, u8);
impl Type {
    pub fn new(sets: [&[&str]; 2]) -> Type {
        let mut t = Type { fonts: vec![], heavy: vec![], normal: vec![], cache: HashMap::new(), plates: vec![], behind: None, panes: vec![], turn: 0, clear: vec![] };
        for (i, set) in sets.iter().enumerate() {
            for path in *set {
                let (file, index) = path.split_once('#').unwrap_or((path, "0"));
                let Ok(file) = std::fs::File::open(file) else { continue };
                let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { continue };
                let map: &'static memmap2::Mmap = Box::leak(Box::new(map));
                if let Ok(f) = FontRef::try_from_slice_and_index(map, index.parse().unwrap_or(0)) {
                    if i == 0 { t.normal.push(t.fonts.len()) } else { t.heavy.push(t.fonts.len()) }
                    t.fonts.push(f);
                }
            }
        }
        t.heavy.extend(t.normal.clone());
        t
    }
    fn find(&self, c: char, bold: bool) -> Option<(usize, GlyphId)> {
        let set = if bold { &self.heavy } else { &self.normal };
        let hit = set.iter().map(|i| (*i, self.fonts[*i].glyph_id(c))).find(|(_, g)| g.0 != 0);
        hit.or_else(|| set.first().map(|i| (*i, GlyphId(0))))
    }
    /// フォントが決めた1文字の大きさに合わせる
    fn scale(&self, f: usize, px: f32) -> PxScale {
        let font = &self.fonts[f];
        PxScale::from(px * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0))
    }
    pub fn width(&self, s: &str, px: f32, bold: bool) -> f32 {
        s.chars().filter_map(|c| self.find(c, bold)).map(|(f, g)| self.fonts[f].as_scaled(self.scale(f, px)).h_advance(g)).sum()
    }
    /// 入りきらなければ「…」で終わらせる
    pub fn fit(&self, s: &str, px: f32, bold: bool, most: f32) -> String {
        if self.width(s, px, bold) <= most {
            return s.into();
        }
        let dots = self.width("…", px, bold);
        let (mut out, mut w) = (String::new(), 0.0);
        for c in s.chars() {
            w += self.width(c.encode_utf8(&mut [0; 4]), px, bold);
            if w + dots > most {
                break;
            }
            out.push(c);
        }
        out.truncate(out.trim_end().len());
        out + "…"
    }
}

/// 縮めた絵を何段か持っておく。小さく描いてもざらつかない。
pub struct Art {
    levels: Vec<Pixmap>,
}
impl Art {
    /// 透明度をまだ掛けていないRGBA
    pub fn new(w: u32, h: u32, rgba: &[u8]) -> Option<Art> {
        let mut p = Pixmap::new(w, h)?;
        for (d, s) in p.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
            *d = ColorU8::from_rgba(s[0], s[1], s[2], s[3]).premultiply();
        }
        let mut levels = vec![p];
        while levels.last()?.width().min(levels.last()?.height()) >= 32 {
            let l = levels.last()?;
            let mut n = Pixmap::new(l.width() / 2, l.height() / 2)?;
            let (lw, src) = (l.width() as usize, l.data());
            let nw = n.width() as usize;
            for (i, px) in n.data_mut().chunks_exact_mut(4).enumerate() {
                let at = (i / nw * 2 * lw + i % nw * 2) * 4;
                for k in 0..4 {
                    px[k] = ((src[at + k] as u32 + src[at + 4 + k] as u32 + src[at + lw * 4 + k] as u32 + src[at + lw * 4 + 4 + k] as u32 + 2) / 4) as u8;
                }
            }
            levels.push(n);
        }
        Some(Art { levels })
    }
    /// 絵の中で目立つ色。灰色や黒は軽く見る。
    pub fn colour(&self) -> Ink {
        let l = self.levels.last().unwrap();
        let (mut sum, mut all) = ([0.0f32; 3], 0.001f32);
        for p in l.pixels() {
            let c = [p.red() as f32, p.green() as f32, p.blue() as f32];
            let hi = c.iter().cloned().fold(0.0, f32::max);
            let w = (hi - c.iter().cloned().fold(255.0, f32::min)) / 255.0 * (hi / 255.0) + 0.01;
            (0..3).for_each(|k| sum[k] += c[k] * w);
            all += w;
        }
        Ink((sum[0] / all) as u8, (sum[1] / all) as u8, (sum[2] / all) as u8, 1.0)
    }
}

pub struct Canvas<'a> {
    pub map: &'a mut Pixmap,
    pub text: &'a mut Type,
    /// 画面の拡大率
    pub s: f32,
    /// これから描くもの全部の濃さ
    pub alpha: f32,
}

fn round_path(r: Box4, c: f32) -> Option<Path> {
    let c = c.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = c * 0.5523;
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut p = PathBuilder::new();
    p.move_to(x0 + c, y0);
    p.line_to(x1 - c, y0);
    p.cubic_to(x1 - c + k, y0, x1, y0 + c - k, x1, y0 + c);
    p.line_to(x1, y1 - c);
    p.cubic_to(x1, y1 - c + k, x1 - c + k, y1, x1 - c, y1);
    p.line_to(x0 + c, y1);
    p.cubic_to(x0 + c - k, y1, x0, y1 - c + k, x0, y1 - c);
    p.line_to(x0, y0 + c);
    p.cubic_to(x0, y0 + c - k, x0 + c - k, y0, x0 + c, y0);
    p.close();
    p.finish()
}

impl Canvas<'_> {
    fn paint(&self, i: Ink) -> Paint<'static> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(Color::from_rgba(i.0 as f32 / 255.0, i.1 as f32 / 255.0, i.2 as f32 / 255.0, (i.3 * self.alpha).clamp(0.0, 1.0)).unwrap());
        p
    }
    fn t(&self) -> Transform {
        Transform::from_scale(self.s, self.s)
    }
    pub fn fill(&mut self, r: Box4, c: f32, i: Ink) {
        if r.w <= 0.1 || r.h <= 0.1 || i.3 * self.alpha < 0.003 {
            return;
        }
        if let Some(p) = round_path(r, c) {
            self.map.fill_path(&p, &self.paint(i), FillRule::Winding, self.t(), None);
        }
    }
    pub fn edge(&mut self, r: Box4, c: f32, w: f32, i: Ink) {
        if let Some(p) = round_path(r.grow(-w / 2.0), c - w / 2.0) {
            self.map.stroke_path(&p, &self.paint(i), &Stroke { width: w, ..Default::default() }, self.t(), None);
        }
    }
    /// ガラスを1枚。同じものは描き直さない。後ろの景色がなければ false
    pub fn glass(&mut self, r: Box4, round: f32, ink: Ink, big: bool) -> bool {
        let Some(h) = &self.text.behind else { return false };
        let s = self.s;
        let q = b((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        if q.w < 2.0 || q.h < 2.0 {
            return true;
        }
        let through = h.through(big);
        if through > 0.0 && self.alpha > 0.0 {
            self.text.clear.push((q, round * s, (through * self.alpha).clamp(0.0, 1.0)));
        }
        // カードは開くときに少し動くので、高さの違いでは描き直さない
        let y = if big { 0 } else { (h.at.1 + q.y) as i32 };
        let key: PaneKey = (h.key(), [(h.at.0 + q.x) as i32, y, q.w as i32, q.h as i32], [ink.0, ink.1, ink.2, (ink.3 * 255.0) as u8], big, (through * 24.0).round() as u8);
        self.text.turn += 1;
        let turn = self.text.turn;
        let at = match self.text.panes.iter().position(|p| p.0 == key) {
            Some(i) => i,
            None => {
                let Some(m) = h.pane(q, round * s, s, ink, big) else { return false };
                if self.text.panes.len() >= 40 {
                    if let Some(old) = (0..self.text.panes.len()).min_by_key(|i| self.text.panes[*i].1) {
                        self.text.panes.swap_remove(old);
                    }
                }
                self.text.panes.push((key, turn, m));
                self.text.panes.len() - 1
            }
        };
        self.text.panes[at].1 = turn;
        let p = PixmapPaint { opacity: self.alpha.clamp(0.0, 1.0), ..Default::default() };
        self.map.draw_pixmap(q.x as i32, q.y as i32, self.text.panes[at].2.as_ref(), &p, Transform::identity(), None);
        true
    }
    /// 影と縁の付いた、大きなカードの下地
    pub fn plate(&mut self, r: Box4, round: f32, ink: Ink) {
        let s = self.s;
        let pad = 14.0;
        // 後ろが透けるときは、下地を塗らずに影だけにする
        let clear = self.text.behind.as_ref().is_some_and(|h| h.through(true) > 0.0);
        let key = ((r.w * s).round() as u32, (r.h * s).round() as u32, [ink.0, ink.1, ink.2], s.to_bits() ^ clear as u32);
        let at = match self.text.plates.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                let Some(mut m) = Pixmap::new(key.0 + (pad * 2.0 * s) as u32, key.1 + (pad * 2.0 * s) as u32) else { return };
                {
                    let mut c = Canvas { map: &mut m, text: self.text, s, alpha: 1.0 };
                    let q = b(pad, pad, r.w, r.h);
                    for (d, a) in [(10.0, 0.025), (6.0, 0.04), (3.0, 0.07), (1.0, 0.1)] {
                        c.fill(b(q.x, q.y + 3.0, q.w, q.h).grow(d), round + d, Ink(0, 0, 0, a));
                    }
                    if clear {
                        // 影も、カードの下になるところは抜いておく
                        if let Some(p) = round_path(q, round) {
                            let t = c.t();
                            c.map.fill_path(&p, &Paint { anti_alias: true, blend_mode: BlendMode::Clear, ..Default::default() }, FillRule::Winding, t, None);
                        }
                    } else {
                        c.fill(q, round, ink);
                        c.edge(q, round, 1.0, Ink(255, 255, 255, 0.12));
                    }
                }
                if self.text.plates.len() >= 6 {
                    self.text.plates.remove(0);
                }
                self.text.plates.push((key, m));
                self.text.plates.len() - 1
            }
        };
        let p = PixmapPaint { opacity: self.alpha.clamp(0.0, 1.0), ..Default::default() };
        // ガラスのときは、上に重ねて影だけを使う
        let (x, y) = (((r.x - pad) * s).round() as i32, ((r.y - pad) * s).round() as i32);
        self.map.draw_pixmap(x, y, self.text.plates[at].1.as_ref(), &p, Transform::identity(), None);
        self.glass(r, round, ink, true);
    }
    pub fn line(&mut self, pts: &[(f32, f32)], w: f32, i: Ink) {
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0, pts[0].1);
        pts[1..].iter().for_each(|q| p.line_to(q.0, q.1));
        if let Some(p) = p.finish() {
            let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
            self.map.stroke_path(&p, &self.paint(i), &s, self.t(), None);
        }
    }
    pub fn shape(&mut self, pts: &[(f32, f32)], i: Ink) {
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0, pts[0].1);
        pts[1..].iter().for_each(|q| p.line_to(q.0, q.1));
        p.close();
        if let Some(p) = p.finish() {
            self.map.fill_path(&p, &self.paint(i), FillRule::Winding, self.t(), None);
        }
    }
    /// 上から時計回りの輪
    pub fn ring(&mut self, at: (f32, f32), r: f32, w: f32, part: f32, i: Ink) {
        let n = (40.0 * part.clamp(0.0, 1.0)).ceil() as usize;
        if n > 0 {
            let pts: Vec<_> = (0..=n).map(|k| {
                let a = k as f32 / n as f32 * part.clamp(0.0, 1.0) * std::f32::consts::TAU;
                (at.0 + a.sin() * r, at.1 - a.cos() * r)
            }).collect();
            self.line(&pts, w, i);
        }
    }
    pub fn art(&mut self, a: &Art, r: Box4, round: f32) {
        let px = r.w.max(r.h) * self.s;
        let l = a.levels.iter().rev().find(|l| l.width().min(l.height()) as f32 >= px).unwrap_or(&a.levels[0]);
        // はみ出す分は切って、枠いっぱいに
        let k = (r.w / l.width() as f32).max(r.h / l.height() as f32);
        let (mx, my) = r.mid();
        let at = Transform::from_scale(k, k).post_translate(mx - l.width() as f32 * k / 2.0, my - l.height() as f32 * k / 2.0);
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.shader = Pattern::new(l.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, self.alpha.clamp(0.0, 1.0), at);
        if let Some(path) = round_path(r, round) {
            let t = self.t();
            self.map.fill_path(&path, &p, FillRule::Winding, t, None);
        }
    }
    /// 高さの真ん中を y に合わせて書き、書いた幅を返す。
    pub fn write(&mut self, s: &str, x: f32, y: f32, size: f32, bold: bool, i: Ink) -> f32 {
        let px = size * self.s;
        let base = ((y + size * 0.36) * self.s).round();
        let mut at = x * self.s;
        let (mw, mh) = (self.map.width() as i32, self.map.height() as i32);
        let a = (i.3 * self.alpha).clamp(0.0, 1.0);
        for c in s.chars() {
            let Some((f, g)) = self.text.find(c, bold) else { continue };
            let scale = self.text.scale(f, px);
            let sub = ((at.fract() + 1.0).fract() * 4.0) as u8;
            let key = (f as u8, g.0, (px * 8.0) as u16, sub);
            if !self.text.cache.contains_key(&key) {
                // 曲名が変わり続けても太らないように
                if self.text.cache.len() > 3000 {
                    self.text.cache.clear();
                }
                let glyph = g.with_scale_and_position(scale, ab_glyph::point(sub as f32 / 4.0, 0.0));
                let m = self.text.fonts[f].outline_glyph(glyph).map_or(Mask { w: 0, h: 0, x: 0, y: 0, a: vec![] }, |o| {
                    let r = o.px_bounds();
                    let (w, h) = (r.width() as usize, r.height() as usize);
                    let mut a = vec![0; w * h];
                    o.draw(|x, y, v| {
                        if let Some(p) = a.get_mut(y as usize * w + x as usize) {
                            *p = (v.clamp(0.0, 1.0).powf(0.85) * 255.0) as u8
                        }
                    });
                    Mask { w, h, x: r.min.x as i32, y: r.min.y as i32, a }
                });
                self.text.cache.insert(key, m);
            }
            let m = &self.text.cache[&key];
            let (ox, oy) = (at.floor() as i32 + m.x, base as i32 + m.y);
            let data = self.map.data_mut();
            for yy in 0..m.h as i32 {
                for xx in 0..m.w as i32 {
                    let (dx, dy) = (ox + xx, oy + yy);
                    let v = m.a[(yy as usize) * m.w + xx as usize];
                    if v == 0 || dx < 0 || dy < 0 || dx >= mw || dy >= mh {
                        continue;
                    }
                    let k = v as f32 / 255.0 * a;
                    let d = &mut data[((dy * mw + dx) * 4) as usize..][..4];
                    for (n, c) in [i.0, i.1, i.2, 255].into_iter().enumerate() {
                        d[n] = (c as f32 * k + d[n] as f32 * (1.0 - k)).round() as u8;
                    }
                }
            }
            at += self.text.fonts[f].as_scaled(scale).h_advance(g);
        }
        at / self.s - x
    }
}
