//! なぎさの背景。真上から見た波打ち際を、計算だけで描く。
//! 全部の画面を1枚の大きな海とみなすので、波が画面をまたいでつながる。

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
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let (u, v) = (u * u * u * (u * (u * 6.0 - 15.0) + 10.0), v * v * v * (v * (v * 6.0 - 15.0) + 10.0));
    let (i, j) = (i as i32, j as i32);
    let (a, b, c, d) = (hash(i, j), hash(i + 1, j), hash(i, j + 1), hash(i + 1, j + 1));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}
fn cloud(mut x: f32, mut y: f32, n: usize) -> f32 {
    let (mut s, mut a, mut all) = (0.0, 0.5, 0.0);
    for _ in 0..n {
        s += noise(x, y) * a;
        all += a;
        a *= 0.5;
        // 少し回しながら細かくする。格子の向きが目立たない
        (x, y) = (x * 1.62 + y * 1.18 + 7.3, y * 1.62 - x * 1.18 + 3.1);
    }
    s / all
}

/// 泡どうしの境目までの近さ。0が境目。網目模様になる
fn net(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut a, mut b) = (9.0f32, 9.0f32);
    for v in j - 1..=j + 1 {
        for u in i - 1..=i + 1 {
            let (px, py) = (u as f32 + 0.12 + hash(u, v) * 0.76, v as f32 + 0.12 + hash(u + 57, v - 91) * 0.76);
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d < a {
                (a, b) = (d, a);
            } else if d < b {
                b = d;
            }
        }
    }
    b - a
}

struct Look {
    deep: C,
    sea: C,
    shallow: C,
    foam: C,
    wet: C,
    sand: C,
    glow: C,
    foam_a: f32,
}
fn look(h: Hour) -> Look {
    match h {
        Hour::Night => Look { deep: hex(0x04121b), sea: hex(0x0a2c39), shallow: hex(0x1f6673), foam: hex(0xb9dfe2), wet: hex(0x141f25), sand: hex(0x232b2e), glow: hex(0x4cc9d9), foam_a: 0.62 },
        Hour::Dusk => Look { deep: hex(0x1c1f3f), sea: hex(0x4a3a63), shallow: hex(0xb8667a), foam: hex(0xffe3cf), wet: hex(0x4b3140), sand: hex(0x7a4c48), glow: hex(0xffb27a), foam_a: 0.72 },
        Hour::Morning => Look { deep: hex(0x1d6f86), sea: hex(0x3a9fae), shallow: hex(0x8fd3cf), foam: hex(0xffffff), wet: hex(0xb79f83), sand: hex(0xdcc8a8), glow: hex(0xe9fff8), foam_a: 0.85 },
    }
}

/// x と y は、メイン画面の高さを1とした場所。
fn colour(l: &Look, x: f32, y: f32, aa: f32) -> C {
    // 岸に近いほど大きい。0が波の先
    let bend = 0.105 * (x * 1.15 + 0.6).sin() + 0.05 * (x * 2.7 + 2.0).sin() + 0.055 * (cloud(x * 1.5 + 3.0, 4.2, 3) - 0.5);
    let slope = 0.20 * (x * 0.42 - 0.3).sin();
    let shore = 0.80 + bend + slope * 0.5;
    let d = y - shore;
    let wx = cloud(x * 2.4, y * 2.4, 4) - 0.5;
    let wy = cloud(x * 2.4 + 31.0, y * 2.4 + 17.0, 4) - 0.5;

    // 海。沖ほど深い
    let far = (-d + wx * 0.10).max(0.0);
    let mut c = mix(l.shallow, l.sea, step(0.0, 0.26, far));
    c = mix(c, l.deep, step(0.16, 0.85, far));
    // 水の中のゆらぎ
    let silk = cloud(x * 3.2 + wx * 2.6, y * 7.5 + wy * 3.0, 4);
    c = mix(c, l.glow, (silk - 0.5).max(0.0) * 0.32 * step(0.75, 0.05, far));
    c = mix(c, l.deep, (0.5 - silk).max(0.0) * 0.55);

    // 砂。波が引いたところは濡れて暗い
    let grain = cloud(x * 60.0, y * 60.0, 3) - 0.5;
    let dune = cloud(x * 2.2 + 9.0, y * 5.0, 4) - 0.5;
    let mut s = mix(l.wet, l.sand, step(0.03, 0.30, d + dune * 0.12));
    s = mix(s, l.wet, (grain * 0.35 + dune * 0.35).clamp(0.0, 0.5));
    let edge = d + wx * 0.05 + (cloud(x * 14.0, y * 14.0, 3) - 0.5) * 0.010;
    // 先のほうの水は薄く、砂が透ける
    let film = step(-0.13, 0.0, edge);
    c = mix(c, mix(s, l.shallow, 0.38), film * 0.75);
    // 波の先が落とす、細い影
    s = mix(s, mix(l.wet, [0.0; 3], 0.45), step(0.030, 0.0, edge) * 0.6);
    // 砂粒と、波の引いたあと
    let speck = hash((x * 1440.0) as i32, (y * 1440.0) as i32 + 77);
    s = mix(s, if speck > 0.5 { l.sand } else { l.wet }, ((speck - 0.5).abs() - 0.30).max(0.0) * 0.9);
    let trace = d + (cloud(x * 2.0 + 77.0, 1.0, 3) - 0.5) * 0.16 - 0.085;
    s = mix(s, l.foam, step(0.0035, 0.0, trace.abs()) * 0.10 * step(0.35, 0.6, cloud(x * 7.0, 9.0, 2)));
    c = mix(c, s, step(-aa, aa, edge));

    // 泡の線。先端がいちばんはっきりして、沖の線ほど細く薄い
    let near = far < 0.62;
    let (nx, ny) = if near { (x + (cloud(x * 9.0, y * 9.0, 3) - 0.5) * 0.050, y + (cloud(x * 9.0 + 5.0, y * 9.0 + 8.0, 3) - 0.5) * 0.050) } else { (0.0, 0.0) };
    let (big, small) = if near { (net(nx * 21.0, ny * 30.0), net(nx * 47.0 + 3.0, ny * 60.0)) } else { (1.0, 1.0) };
    let patch = cloud(x * 6.5 + 40.0, y * 9.0, 3);
    for (k, (at, wide, a)) in [(0.0f32, 0.0085f32, 1.0f32), (0.072, 0.0075, 0.55), (0.165, 0.0065, 0.36), (0.30, 0.0055, 0.20), (0.47, 0.0045, 0.11)].into_iter().enumerate() {
        let k = k as f32;
        let wob = 0.030 * (x * (2.1 + k * 0.7) + k * 1.9).sin() + (cloud(x * 3.0 + k * 13.0, k * 5.0, 3) - 0.5) * 0.085;
        let e = edge + at + if k > 0.0 { wob } else { 0.0 };
        // 線は途切れたり、太くなったりする
        let t = wide * (0.35 + 1.5 * cloud(x * 5.0 + k * 7.0, k * 3.0, 3));
        let line = step(t + aa, t * 0.25, e.abs());
        let broken = step(0.30, 0.56, cloud(x * 4.0 + k * 21.0, y * 4.0, 2) + 0.16);
        // 線の沖側に残る、網目の泡。離れるほど網が細くなって、ちぎれて消える
        let reach = 0.030 + 0.075 * step(0.32, 0.68, cloud(x * 3.6 + k * 11.0, k * 7.0, 3));
        let gone = (-e / reach).clamp(0.0, 1.0);
        let behind = if e < 0.0 { (1.0 - gone).powf(1.3) } else { 0.0 };
        let thin = 0.30 * (1.0 - gone) + 0.02;
        let web = step(thin, thin * 0.25, big).max(0.55 * step(thin * 0.9, 0.0, small));
        let f = (line * broken).max(web * behind * step(0.30, 0.55, patch + 0.25 * (1.0 - gone)) * 0.72);
        c = mix(c, l.foam, f * a * l.foam_a);
    }
    c
}

/// 画面1枚分のRGB。`at` は画面全体の中での左上、`tall` はメイン画面の高さ（どちらもピクセル）。
pub fn paint(h: Hour, at: (i32, i32), size: (u32, u32), tall: f32) -> Vec<u8> {
    let l = look(h);
    let (w, ht) = (size.0 as usize, size.1 as usize);
    let mut out = vec![0u8; w * ht * 3];
    // パソコンが重くならないように、使うのは半分まで
    let n = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
    let rows = ht.div_ceil(n).max(1);
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(rows * w * 3).enumerate() {
            let l = &l;
            s.spawn(move || {
                for (i, px) in part.chunks_exact_mut(3).enumerate() {
                    let (px_x, px_y) = (i % w, i / w + k * rows);
                    let (x, y) = ((at.0 + px_x as i32) as f32 / tall, (at.1 + px_y as i32) as f32 / tall);
                    let c = colour(l, x, y, 1.0 / tall);
                    // 暗い色の境目がしま模様にならないように、ごく細かい粒を混ぜる
                    let g = hash(px_x as i32 * 3 + at.0, px_y as i32 * 7 + 11) + hash(px_x as i32 * 5 + 1, px_y as i32) - 1.0;
                    for j in 0..3 {
                        px[j] = (c[j].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + g * 1.3 + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
            });
        }
    });
    out
}
