//! ガラスの質感。壁紙を小さくぼかしておき、縁で光が曲がるように読み取って、島やカードの下地にする。
//! 画面の写し取りはしない。読むのは壁紙の絵だけなので軽く、開いている窓の中身にも触れない。
use crate::paint::{Box4, Ink};
use tiny_skia::Pixmap;

type C = [f32; 3];

/// 小さくした壁紙。`K` ピクセルが1マス
#[derive(Clone)]
struct Soft {
    w: usize,
    h: usize,
    px: Vec<[u8; 3]>,
}
const K: usize = 4;
impl Soft {
    fn blur(&self, r: usize) -> Soft {
        // 平均を縦横に3回ずつ。なめらかなぼかしとほとんど同じになる
        let mut a = self.clone();
        for _ in 0..3 {
            for flip in [false, true] {
                let (n, m) = if flip { (a.w, a.h) } else { (a.h, a.w) };
                let at = |i: usize, j: usize| if flip { j * a.w + i } else { i * a.w + j };
                let mut out = a.px.clone();
                for i in 0..n {
                    let get = |j: isize| a.px[at(i, j.clamp(0, m as isize - 1) as usize)];
                    let mut sum = [0i32; 3];
                    for j in -(r as isize)..=r as isize {
                        (0..3).for_each(|k| sum[k] += get(j)[k] as i32);
                    }
                    let all = 2 * r as i32 + 1;
                    for j in 0..m {
                        out[at(i, j)] = sum.map(|x| ((x + all / 2) / all) as u8);
                        let (p, q) = (get(j as isize + r as isize + 1), get(j as isize - r as isize));
                        (0..3).for_each(|k| sum[k] += p[k] as i32 - q[k] as i32);
                    }
                }
                a.px = out;
            }
        }
        a
    }
    /// 画面のピクセルの場所で読む
    fn at(&self, x: f32, y: f32) -> C {
        let (x, y) = ((x / K as f32 - 0.5).clamp(0.0, self.w as f32 - 1.001), (y / K as f32 - 0.5).clamp(0.0, self.h as f32 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| self.px[j.min(self.h - 1) * self.w + i.min(self.w - 1)];
        let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
        std::array::from_fn(|k| (a[k] as f32 * (1.0 - u) + b[k] as f32 * u) * (1.0 - v) + (c[k] as f32 * (1.0 - u) + d[k] as f32 * u) * v)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    Fill,
    Stretch,
    /// 全体が入るように。余りは地の色
    Inside,
    /// 全部の画面で1枚。画面全体の中での (x, y, 幅, 高さ)
    Span(i32, i32, i32, i32),
}

/// 画面1枚分の、ぼかした壁紙
pub struct Back {
    /// 作り直すたびに変わる番号
    pub id: u64,
    thin: Soft,
    thick: Soft,
}
impl Back {
    /// `rgb` は壁紙の絵。`size` は画面の大きさ
    pub fn new(id: u64, rgb: &[u8], (iw, ih): (usize, usize), size: (usize, usize), fit: Fit, ground: [u8; 3]) -> Option<Back> {
        if iw == 0 || ih == 0 || rgb.len() < iw * ih * 3 || size.0 < K || size.1 < K {
            return None;
        }
        let (w, h) = (size.0.div_ceil(K), size.1.div_ceil(K));
        let (sx, sy) = (size.0 as f32 / iw as f32, size.1 as f32 / ih as f32);
        // 絵の1ピクセルが、画面の何ピクセルになるか
        let (kx, ky, ox, oy) = match fit {
            Fit::Stretch => (sx, sy, 0.0, 0.0),
            Fit::Fill | Fit::Inside => {
                let k = if fit == Fit::Fill { sx.max(sy) } else { sx.min(sy) };
                (k, k, (size.0 as f32 - iw as f32 * k) / 2.0, (size.1 as f32 - ih as f32 * k) / 2.0)
            }
            Fit::Span(x, y, aw, ah) => {
                let k = (aw as f32 / iw as f32).max(ah as f32 / ih as f32);
                (k, k, (aw as f32 - iw as f32 * k) / 2.0 - x as f32, (ah as f32 - ih as f32 * k) / 2.0 - y as f32)
            }
        };
        const N: usize = 4;
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut s = [0u32; 3];
                for i in 0..N * N {
                    let u = ((x * K) as f32 + (i % N) as f32 + 0.5 - ox) / kx;
                    let v = ((y * K) as f32 + (i / N) as f32 + 0.5 - oy) / ky;
                    let c = if u < 0.0 || v < 0.0 || u >= iw as f32 || v >= ih as f32 {
                        ground
                    } else {
                        let at = (v as usize * iw + u as usize) * 3;
                        [rgb[at], rgb[at + 1], rgb[at + 2]]
                    };
                    (0..3).for_each(|k| s[k] += c[k] as u32);
                }
                px.push(s.map(|v| (v / (N * N) as u32) as u8));
            }
        }
        let one = Soft { w, h, px };
        Some(Back { id, thin: one.blur(1), thick: one.blur(9) })
    }
}

/// バーの窓の後ろにあるもの
#[derive(Clone)]
pub struct Behind {
    pub back: std::rc::Rc<Back>,
    /// 窓の左上が、画面のどこにあるか
    pub at: (f32, f32),
    /// 最大化した窓とつなぐ帯の色と、濃さ
    pub tone: [f32; 3],
    pub fade: f32,
    /// 島の後ろの窓を透かす量。0なら壁紙のガラス、1なら下に敷いた窓のガラスに任せる
    pub low: f32,
    /// カードのほう
    pub high: f32,
}
impl Behind {
    /// 同じ見た目になるかどうかの印
    pub fn through(&self, big: bool) -> f32 {
        if big { self.high } else { self.low }.clamp(0.0, 1.0)
    }
    pub fn key(&self) -> (u64, [u8; 3], u8) {
        let f = (self.fade.clamp(0.0, 1.0) * 24.0).round() as u8;
        (self.back.id, if f == 0 { [0; 3] } else { self.tone.map(|x| x as u8) }, f)
    }
    /// 角の丸いガラスを1枚描く。`r` は窓の中のピクセル、`dots` はガラス模様の拡大率
    pub fn pane(&self, r: Box4, round: f32, s: f32, ink: Ink, big: bool) -> Option<Pixmap> {
        let (w, h) = (r.w.round().max(1.0), r.h.round().max(1.0));
        let mut m = Pixmap::new(w as u32, h as u32)?;
        let round = round.min(w / 2.0).min(h / 2.0);
        let bezel = if big { 20.0 * s } else { 15.0 * s };
        let bend = if big { 26.0 * s } else { 17.0 * s };
        let soft = if big { &self.back.thick } else { &self.back.thin };
        // 色の付いた島（ボタンなど）は、色をはっきり残す
        let amount = if big { 0.58 } else if ink.3 > 0.99 { 0.72 } else { 0.42 };
        let most = if big { 0.055 } else { 0.10 };
        let fade = if big { 0.0 } else { self.fade.clamp(0.0, 1.0) };
        let through = self.through(big);
        // 下に敷いたガラスの上に、この濃さで色を重ねる
        let veil = if big { 0.68 } else if ink.3 > 0.99 { 0.80 } else { 0.62 };
        let tint = [ink.0 as f32, ink.1 as f32, ink.2 as f32];
        let lin = |c: C| (0.2126 * (c[0] / 255.0).powf(2.2)) + 0.7152 * (c[1] / 255.0).powf(2.2) + 0.0722 * (c[2] / 255.0).powf(2.2);
        let ww = w as usize;
        for (i, out) in m.pixels_mut().iter_mut().enumerate() {
            let (x, y) = ((i % ww) as f32 + 0.5, (i / ww) as f32 + 0.5);
            // 縁までの距離と、いちばん近い縁の向き
            let (px, py) = (x - w / 2.0, y - h / 2.0);
            let (qx, qy) = (px.abs() - (w / 2.0 - round), py.abs() - (h / 2.0 - round));
            let (cx, cy) = (qx.max(0.0), qy.max(0.0));
            let len = (cx * cx + cy * cy).sqrt();
            let d = round - len - qx.max(qy).min(0.0);
            let cover = (d + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let (nx, ny) = if len > 0.0 { (cx / len, cy / len) } else if qx > qy { (1.0, 0.0) } else { (0.0, 1.0) };
            let (nx, ny) = (nx * px.signum(), ny * py.signum());
            // 縁に近いほど、レンズのように外の景色を引き込む
            let t = (1.0 - d / bezel).clamp(0.0, 1.0);
            let pull = t * t * bend;
            let (gx, gy) = (self.at.0 + r.x + x, self.at.1 + r.y + y);
            let mut c = soft.at(gx + nx * pull, gy + ny * pull);
            if fade > 0.0 {
                c = std::array::from_fn(|k| c[k] + (self.tone[k] - c[k]) * fade);
            }
            // すりガラスごしでも、色はあざやかに
            let grey = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            c = c.map(|v| (grey + (v - grey) * 1.5).clamp(0.0, 255.0));
            c = std::array::from_fn(|k| c[k] + (tint[k] - c[k]) * amount);
            // 明るい壁紙でも白い文字が読めるように、明るさに天井を付ける
            if ink.3 <= 0.99 || big {
                let l = lin(c);
                if l > most {
                    let k = ((most + (l - most) * 0.10) / l).powf(1.0 / 2.2);
                    c = c.map(|v| v * k);
                }
            }
            // 上からの光、縁の内側のほのかな明るさ、縁に走る細い光
            let lit = (-nx * 0.50 - ny * 0.87).max(0.0);
            let under = (nx * 0.50 + ny * 0.87).max(0.0);
            let sheen = 0.030 * (1.0 - y / h.min(60.0 * s)).max(0.0);
            let glow = t.powi(3) * (0.02 + 0.04 * lit + 0.02 * under);
            let line = (1.0 - (d - 0.6 * s).abs() / (0.8 * s)).clamp(0.0, 1.0) * (0.08 + 0.25 * lit * lit + 0.12 * under * under);
            let white = (sheen + glow + line).min(0.8);
            // ごく細かい粒で、色の段を消す
            let g = ((i as u32).wrapping_mul(0x9e37_79b1).rotate_left(13).wrapping_mul(0x85eb_ca77) >> 24) as f32 / 255.0 - 0.5;
            let c = std::array::from_fn::<f32, 3, _>(|k| c[k] + (tint[k] - c[k]) * through);
            let body = 1.0 - (1.0 - veil) * through;
            let whole = body + (1.0 - body) * white;
            let v = c.map(|v| ((v * body * (1.0 - white) + 255.0 * white + g * 1.6).clamp(0.0, 255.0) * cover) as u8);
            let a = (whole * cover * 255.0).round() as u8;
            *out = tiny_skia::PremultipliedColorU8::from_rgba(v[0].min(a), v[1].min(a), v[2].min(a), a)?;
        }
        Some(m)
    }
}
