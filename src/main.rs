#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! なぎさ：必ず元に戻せる、Windows 11用のタスクバー。
mod paint;
mod ui;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::main();
}

/// Windows以外では、見た目を絵に書き出すだけ。
#[cfg(not(windows))]
fn main() {
    use std::rc::Rc;
    use ui::*;
    let mut text = paint::Type::new([&["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc#0"], &["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc#0"]]);
    let icon = |r: u8, g: u8, b: u8| {
        let mut v = vec![];
        for y in 0..96i32 {
            for x in 0..96i32 {
                let d = ((x - 48).abs() - 28).max(0).pow(2) + ((y - 48).abs() - 28).max(0).pow(2);
                let l = 1.0 - y as f32 / 300.0;
                v.extend([(r as f32 * l) as u8, (g as f32 * l) as u8, (b as f32 * l) as u8, if d < 256 { 255 } else { 0 }]);
            }
        }
        Rc::new(paint::Art::new(96, 96, &v).unwrap())
    };
    let cover = icon(240, 130, 90);
    let app = |id: &str, i, open, active| App { id: id.into(), name: id.into(), icon: i, open, active, alert: id == "Discord" };
    let mut m = Model {
        apps: vec![app("エクスプローラー", Some(icon(255, 200, 80)), 1, false), app("Google Chrome", Some(icon(80, 160, 240)), 2, true), app("Blender", Some(icon(240, 130, 40)), 1, false), app("Discord", Some(icon(110, 110, 240)), 1, false), app("すいすい", None, 0, false), app("Visual Studio Code", Some(icon(40, 140, 210)), 0, false)],
        media: Some(Media { title: "夜明けのドライブ".into(), artist: "架空のバンド".into(), tint: cover.colour(), art: Some(cover), playing: true, at: 83.0, len: 214.0 }),
        cpu: 0.41, mem: 0.93, volume: Some((0.45, false)), date: "12/25（金）".into(), time: "22:58".into(), replaced: true, peeking: false, card: None,
    };
    let mut n = 0;
    let mut shot = |m: &Model, mouse: Option<(f32, f32)>, wait: f32, s: f32| {
        let mut u = Ui::new();
        u.sync(&m.apps);
        let mut p = tiny_skia::Pixmap::new((1500.0 * s) as u32, (TALL * s) as u32).unwrap();
        for _ in 0..(wait * 60.0) as u32 {
            u.frame(m, mouse, 1.0 / 60.0, &mut p, &mut text, s);
            u.news = None;
        }
        let t = std::time::Instant::now();
        for _ in 0..50 {
            u.frame(m, mouse, 0.0001, &mut p, &mut text, s);
        }
        println!("{n}: {:.2} ms/こま, 押せる場所 {}", t.elapsed().as_secs_f32() * 20.0, u.hits.len());
        p.save_png(format!("/tmp/n{n}.png")).unwrap();
        n += 1;
    };
    shot(&m, None, 6.0, 1.0);
    shot(&m, Some((705.0, 276.0)), 1.0, 1.0);
    m.card = Some(Card::Media);
    shot(&m, None, 6.0, 1.0);
    m.card = Some(Card::Confirm(12));
    shot(&m, None, 6.0, 1.0);
    m.replaced = false;
    m.card = Some(Card::Notice("お試しモードで始めました".into(), "前回うまく終わらなかったので、念のためタスクバーを残しています".into()));
    m.media.as_mut().unwrap().playing = false;
    m.volume = Some((0.3, true));
    shot(&m, None, 6.0, 1.0);
    m.card = None;
    shot(&m, None, 6.0, 2.0);
}
