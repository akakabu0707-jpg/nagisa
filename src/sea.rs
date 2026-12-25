//! なぎさの背景。薄いシートが何枚も重なって巻き上がる波を、立体として組み立てて描く。
//! 全部の画面を1つの大きな景色とみなすので、波が画面をまたいでつながる。

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hour {
    Night,
    Dusk,
    Morning,
}
impl Hour {
    pub const ALL: [(Hour, &'static str, &'static str); 3] = [(Hour::Night, "night", "夜"), (Hour::Dusk, "dusk", "夕方"), (Hour::Morning, "morning", "朝")];
}

type C = [f32; 3];
fn hex(x: u32) -> C {
    // 明るさをまっすぐに直してから混ぜると、濁らない
    [16, 8, 0].map(|s| ((x >> s & 255) as f32 / 255.0).powf(2.2))
}
fn mix(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

struct Look {
    top: C,
    low: C,
    lamp: C,
    rim: C,
    light: C,
    body: C,
    deep: C,
    /// 裏側の色
    back: C,
    /// 奥にいくほど溶け込む色
    haze: C,
}
fn look(h: Hour) -> Look {
    match h {
        Hour::Night => Look { top: hex(0x060f18), low: hex(0x0d2230), lamp: hex(0x1d5464), rim: hex(0xa8f4f4), light: hex(0x46cddb), body: hex(0x0b7fa3), deep: hex(0x021528), back: hex(0x2557a8), haze: hex(0x0a1d2a) },
        Hour::Dusk => Look { top: hex(0x231a44), low: hex(0x5a2f58), lamp: hex(0xd0717a), rim: hex(0xffe9cf), light: hex(0xffab7c), body: hex(0xe04a6c), deep: hex(0x2f0b45), back: hex(0x8447d0), haze: hex(0x3a2150) },
        Hour::Morning => Look { top: hex(0x9dc3d1), low: hex(0xd6e6e6), lamp: hex(0xf6fbf7), rim: hex(0xf4ffff), light: hex(0x86ecea), body: hex(0x14a3bd), deep: hex(0x053a5e), back: hex(0x3f7be0), haze: hex(0xb9d5dc) },
    }
}

type P3 = [f32; 3];
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: P3) -> P3 {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// 網の1点。画面での場所と奥行き、面の向き、縁からの深さ、となりのシートとのすき間
#[derive(Clone, Copy)]
struct Dot {
    x: f32,
    y: f32,
    z: f32,
    n: P3,
    t: f32,
    gap: f32,
    hue: f32,
}
struct Sheet {
    wide: usize,
    dots: Vec<Dot>,
}

/// 進む向きを少しずつ曲げながら線を引く。角度は度、上向きが正。
fn draw(start: (f32, f32), turns: &[(f32, f32)], end: f32) -> Vec<(f32, f32)> {
    // turns: (道のり, その地点での向き)
    let n = 1100;
    let (mut x, mut y) = start;
    let mut v = vec![];
    for i in 0..=n {
        let s = end * i as f32 / n as f32;
        let k = turns.iter().position(|t| t.0 > s).unwrap_or(turns.len()).clamp(1, turns.len() - 1);
        let (a, b) = (turns[k - 1], turns[k]);
        let at = |i: usize| turns[i.min(turns.len() - 1)];
        let (p, q) = (at(k.saturating_sub(2)), at(k + 1));
        // 点と点の間を、なめらかな曲線でつなぐ
        let h = (b.0 - a.0).max(1e-5);
        let u = ((s - a.0) / h).clamp(0.0, 1.0);
        let m0 = if a.0 > p.0 { (b.1 - p.1) / (b.0 - p.0) * h } else { 0.0 };
        let m1 = if q.0 > b.0 { (q.1 - a.1) / (q.0 - a.0) * h } else { b.1 - a.1 };
        let (u2, u3) = (u * u, u * u * u);
        let d = (2.0 * u3 - 3.0 * u2 + 1.0) * a.1 + (u3 - 2.0 * u2 + u) * m0 + (-2.0 * u3 + 3.0 * u2) * b.1 + (u3 - u2) * m1;
        v.push((x, y));
        let r = d.to_radians();
        x += r.cos() * end / n as f32;
        y -= r.sin() * end / n as f32;
    }
    v
}

const EYE: (f32, f32) = (0.95, 0.30);

/// 親の線を、内側へ平行にずらしながら重ねた束。
struct Bundle {
    line: Vec<(f32, f32)>,
    count: usize,
    /// シートの間隔と、奥行きの長さ
    pitch: f32,
    long: f32,
    near: f32,
    lean: (f32, f32),
    /// 場所ごとの間隔の倍率（道のりの割合、倍率）
    fan: Vec<(f32, f32)>,
    /// 内側のシートほど、先を短くする割合
    short: f32,
    /// 根元の後ろへ回り込み始めるところ
    tuck: f32,
    /// 色を裏の色へ寄せる量（始まり、終わり）
    hue: (f32, f32),
}
fn between(v: &[(f32, f32)], x: f32) -> f32 {
    let k = v.iter().position(|p| p.0 > x).unwrap_or(v.len()).clamp(1, v.len() - 1);
    let (a, b) = (v[k - 1], v[k]);
    a.1 + (b.1 - a.1) * step(a.0, b.0, x)
}
impl Bundle {
    fn build(&self) -> Vec<Sheet> {
        let l = &self.line;
        let n = l.len();
        let deep = 30;
        let run: Vec<P3> = (0..n).map(|k| {
            let (a, b) = (l[k.saturating_sub(1)], l[(k + 1).min(n - 1)]);
            unit([b.0 - a.0, b.1 - a.1, 0.0])
        }).collect();
        (0..self.count).map(|i| {
            let u = i as f32 / (self.count - 1).max(1) as f32;
            let end = ((1.0 - self.short * u.powf(1.2) ) * n as f32) as usize;
            // 端の少し手前から、間隔がすぼまる
            let mut dots = Vec::with_capacity(end * (deep + 1));
            for k in 0..end.min(n) {
                let s = k as f32 / n as f32;
                let wide = self.pitch * between(&self.fan, s);
                // 間隔は1枚ごとに少し違う
                let row = |i: f32| wide * (i + 0.22 * (i * 2.4 + s * 5.0).sin());
                // 先は、外側のシートに寄り添いながら細くなって終わる
                let tip = if self.tuck < 1.0 { step(0.985, 1.0, k as f32 / end as f32) } else { 0.0 };
                let off = row(i as f32) + (row((i as f32 - 1.0).max(0.0)) - row(i as f32)) * tip;
                // 巻き終わりは、根元の後ろへ回り込む
                let away = if self.tuck < 1.0 { 0.24 * step(self.tuck, 1.0, s) } else { 0.0 };
                // 進む向きの右手側（巻くときの内側）
                let edge = (l[k].0 - run[k][1] * off, l[k].1 + run[k][0] * off);
                let sway = (s * 9.0 + u * 1.3).sin();
                // 奥へは、いつも巻きの外側へ広がりながら伸びる。となりのシートとの間にすき間ができない
                let open = 0.27 + 0.10 * sway;
                let into = [self.lean.0 + open * run[k][1], self.lean.1 - open * run[k][0], 1.0];
                let long = self.long * (0.75 + 0.25 * (s * 8.0 + 0.6).sin());
                for j in 0..=deep {
                    let t = (j as f32 / deep as f32).powf(1.6);
                    let bend = 0.22 * t * t;
                    let q = [edge.0 + (into[0] + bend * run[k][1] * 0.6) * t * long, edge.1 + (into[1] + bend * 0.4) * t * long, self.near + away + t * long];
                    let into2 = [into[0] + 1.8 * bend * run[k][1], into[1] + 1.2 * bend, 1.0];
                    let f = 1.9 / (1.9 + q[2]);
                    dots.push(Dot { x: EYE.0 + (q[0] - EYE.0) * f, y: EYE.1 + (q[1] - EYE.1) * f, z: q[2], n: unit(cross(run[k], into2)), t: t * long, gap: if i == 0 { wide * 2.6 } else { wide }, hue: self.hue.0 + (self.hue.1 - self.hue.0) * s + 0.10 * (u - 0.5) });
                }
            }
            Sheet { wide: deep + 1, dots }
        }).collect()
    }
}
/// 線の、いちばん先が (x, y) に来るように動かす
fn place(mut v: Vec<(f32, f32)>, from: usize, to: (f32, f32)) -> Vec<(f32, f32)> {
    // 先のほうの輪の、真ん中
    let part = &v[v.len() * from / 100..];
    let (sx, sy) = part.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (dx, dy) = (to.0 - sx / part.len() as f32, to.1 - sy / part.len() as f32);
    v.iter_mut().for_each(|p| *p = (p.0 + dx, p.1 + dy));
    v
}

fn scene() -> Vec<Sheet> {
    let mut v = vec![];
    // 主役。左の遠くから来て、メイン画面で大きく巻く波
    let r = 0.36;
    let arc = |deg: f32, r: f32| deg.to_radians() * r;
    let climb = 3.9;
    let mut turns = vec![(0.0, 4.0), (0.8, -8.0), (1.6, 9.0), (2.4, -9.0), (3.1, 1.0), (climb, 62.0)];
    let (mut at, mut deg, mut rr) = (climb + 0.10, 66.0f32, r);
    turns.push((at, deg));
    while deg > -372.0 {
        at += arc(24.0, rr);
        deg -= 24.0;
        rr *= 0.955;
        turns.push((at, deg));
    }
    v.extend(Bundle { line: place(draw((0.0, 0.0), &turns, at), 72, (1.02, 0.41)), count: 11, pitch: 0.030, long: 0.46, near: 0.0, lean: (0.05, -0.05), fan: vec![(0.0, 1.5), (0.30, 1.1), (0.45, 1.6), (0.57, 0.95), (0.68, 0.80), (0.80, 0.70), (0.90, 0.62), (1.0, 0.58)], short: 0.0, tuck: 0.76, hue: (0.55, -0.05) }.build());
    // 少し奥の、小さめの波
    let r2 = 0.24;
    let mut turns = vec![(0.0, 2.0), (1.0, -4.0), (2.0, 5.0), (3.2, -3.0), (4.2, 3.0), (4.9, 15.0), (5.5, -2.0), (6.05, 58.0)];
    let (mut at, mut deg, mut rr) = (6.14, 62.0f32, r2);
    turns.push((at, deg));
    while deg > -250.0 {
        at += arc(24.0, rr);
        deg -= 24.0;
        rr *= 0.955;
        turns.push((at, deg));
    }
    v.extend(Bundle { line: place(draw((0.0, 0.0), &turns, at), 78, (2.55, 0.52)), count: 10, pitch: 0.021, long: 0.62, near: 0.45, lean: (0.03, -0.05), fan: vec![(0.0, 1.6), (0.62, 1.9), (0.80, 1.35), (0.88, 0.95), (0.95, 0.78), (1.0, 0.45)], short: 0.040, tuck: 0.92, hue: (-0.6, 0.80) }.build());
    // 手前を横切る、ゆるいうねり
    v.extend(Bundle { line: draw((-3.4, 1.12), &[(0.0, 3.0), (0.9, -6.0), (1.7, 6.0), (2.6, -4.0), (3.4, 3.0), (4.2, 13.0), (5.1, 18.0), (5.9, 7.0), (6.6, -13.0), (7.4, 3.0), (8.2, 8.0), (9.0, -5.0)], 9.0), count: 9, pitch: 0.036, long: 0.55, near: -0.28, lean: (0.03, -0.02), fan: vec![(0.0, 1.0), (0.2, 1.5), (0.38, 0.8), (0.55, 1.5), (0.72, 0.9), (0.88, 1.5), (1.0, 1.0)], short: 0.0, tuck: 1.0, hue: (0.9, 0.35) }.build());
    v
}

fn back(l: &Look, x: f32, y: f32) -> C {
    let c = mix(l.top, l.low, step(-0.1, 1.15, y));
    let r = ((x - 0.75).powi(2) * 0.42 + (y - 0.38).powi(2)).sqrt();
    mix(c, l.lamp, (1.0 - r / 0.95).max(0.0).powi(2) * 0.85)
}

/// 面の1点の色
fn shade(l: &Look, n: P3, t: f32, gap: f32, z: f32, hue: f32) -> C {
    // こちらを向いている面が、表か裏か
    let front = n[2] < 0.0;
    let n = if front { n } else { [-n[0], -n[1], -n[2]] };
    let sun = unit([-0.46, -0.74, -0.52]);
    let fill = unit([0.75, 0.25, -0.60]);
    let day = dot(n, sun).max(0.0);
    let day2 = dot(n, fill).max(0.0);
    let (light, body) = (mix(l.light, l.back, hue * 0.55), mix(l.body, l.back, hue));
    // 下を向いた面は、少しずつ裏の色へ
    let under = step(-0.55, 0.65, n[1]);
    let (light, body) = (mix(light, l.back, 0.45 * under), mix(body, l.back, 0.62 * under));
    // せまいすき間の奥には、光が届かない
    let open = 1.0 / (1.0 + (t / (gap * 2.3 + 0.004)).powf(1.5));
    let v = (0.12 + 0.88 * day + 0.30 * day2) * (0.07 + 0.93 * open);
    let mut c = mix(l.deep, body, step(0.02, 0.46, v));
    c = mix(c, light, step(0.38, 1.02, v));
    // つや
    let half = unit([sun[0], sun[1], sun[2] - 1.0]);
    let gloss = dot(n, half).max(0.0).powf(26.0);
    c = mix(c, l.rim, gloss * 0.55 * open);
    // すれすれに見える面は明るい
    let skim = (1.0 - n[2].abs()).powi(4);
    c = mix(c, light, skim * 0.40 * open);
    // 薄いシートの縁に、光が通る
    c = mix(c, light, (-t / 0.011).exp() * 0.40);
    c = mix(c, l.rim, step(0.0040, 0.0014, t) * (0.62 + 0.38 * day));
    mix(c, l.haze, ((z - 0.25) * 0.55).clamp(0.0, 0.5))
}

/// 画面1枚分のRGB。`at` は画面全体の中での左上、`tall` はメイン画面の高さ（どちらもピクセル）。
pub fn paint(h: Hour, at: (i32, i32), size: (u32, u32), tall: f32) -> Vec<u8> {
    let l = look(h);
    let sheets = scene();
    let (w, ht) = (size.0 as usize, size.1 as usize);
    let mut out = vec![0u8; w * ht * 3];
    // 縦横2倍の細かさで描いてから縮める。メモリを使いすぎないように、横長に切り分けて順番に
    const SS: usize = 2;
    let rows = 120;
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 6));
    let jobs = std::sync::Mutex::new(out.chunks_mut(rows * w * 3).enumerate().collect::<Vec<_>>());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let (tw, th) = (w * SS, rows * SS);
                let mut depth = vec![f32::MAX; tw * th];
                let mut paint = vec![[0.0f32; 3]; tw * th];
                loop {
                    let Some((k, part)) = jobs.lock().ok().and_then(|mut j| j.pop()) else { return };
                    let top = k * rows;
                    let scale = tall * SS as f32;
                    let (ox, oy) = (at.0 as f32 * SS as f32, (at.1 as f32 + top as f32) * SS as f32);
                    depth.fill(f32::MAX);
                    for (i, p) in paint.iter_mut().enumerate() {
                        *p = back(&l, ((i % tw) as f32 + 0.5 + ox) / scale, ((i / tw) as f32 + 0.5 + oy) / scale);
                    }
                    for sh in &sheets {
                        let d = &sh.dots;
                        let lines = d.len() / sh.wide;
                        for a in 0..lines - 1 {
                            for b in 0..sh.wide - 1 {
                                let q = [a * sh.wide + b, a * sh.wide + b + 1, (a + 1) * sh.wide + b, (a + 1) * sh.wide + b + 1];
                                for t in [[q[0], q[1], q[2]], [q[1], q[3], q[2]]] {
                                    tri(&l, t.map(|i| &d[i]), (ox, oy, scale), (tw, th), &mut depth, &mut paint);
                                }
                            }
                        }
                    }
                    for (i, px) in part.chunks_exact_mut(3).enumerate() {
                        let (x, y) = (i % w, i / w);
                        let mut c = [0.0f32; 3];
                        for yy in 0..SS {
                            for xx in 0..SS {
                                let p = paint[(y * SS + yy) * tw + x * SS + xx];
                                (0..3).for_each(|j| c[j] += p[j] / (SS * SS) as f32);
                            }
                        }
                        // 暗い色の境目がしま模様にならないように、ごく細かい粒を混ぜる
                        let (gx, gy) = (x as i32 + at.0, (y + top) as i32 + at.1);
                        let g = hash(gx * 3, gy * 7 + 11) + hash(gx * 5 + 1, gy) - 1.0;
                        for j in 0..3 {
                            px[j] = (c[j].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + g * 1.2 + 0.5).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            });
        }
    });
    out
}

fn tri(l: &Look, p: [&Dot; 3], (ox, oy, s): (f32, f32, f32), (tw, th): (usize, usize), depth: &mut [f32], paint: &mut [C]) {
    let q = p.map(|d| (d.x * s - ox, d.y * s - oy));
    let (y0, y1) = (q.iter().map(|q| q.1).fold(f32::MAX, f32::min), q.iter().map(|q| q.1).fold(f32::MIN, f32::max));
    if y1 < 0.0 || y0 >= th as f32 {
        return;
    }
    let (x0, x1) = (q.iter().map(|q| q.0).fold(f32::MAX, f32::min), q.iter().map(|q| q.0).fold(f32::MIN, f32::max));
    if x1 < 0.0 || x0 >= tw as f32 {
        return;
    }
    let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[1].1 - q[0].1) * (q[2].0 - q[0].0);
    if area.abs() < 1e-6 {
        return;
    }
    let inv = 1.0 / area;
    for y in y0.floor().max(0.0) as usize..=(y1.ceil() as usize).min(th - 1) {
        for x in x0.floor().max(0.0) as usize..=(x1.ceil() as usize).min(tw - 1) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let a = ((q[1].0 - px) * (q[2].1 - py) - (q[1].1 - py) * (q[2].0 - px)) * inv;
            let b = ((q[2].0 - px) * (q[0].1 - py) - (q[2].1 - py) * (q[0].0 - px)) * inv;
            let c = 1.0 - a - b;
            if a < -1e-4 || b < -1e-4 || c < -1e-4 {
                continue;
            }
            let m = |f: fn(&Dot) -> f32| f(p[0]) * a + f(p[1]) * b + f(p[2]) * c;
            let z = m(|d| d.z);
            let i = y * tw + x;
            if z < depth[i] {
                depth[i] = z;
                let n = unit([m(|d| d.n[0]), m(|d| d.n[1]), m(|d| d.n[2])]);
                paint[i] = shade(l, n, m(|d| d.t).max(0.0), m(|d| d.gap).max(1e-4), z, m(|d| d.hue).clamp(0.0, 1.0));
            }
        }
    }
}
