#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! なぎさ：必ず元に戻せる、Windows 11用のタスクバー。
mod cal;
mod glass;
#[cfg_attr(not(windows), allow(dead_code))]
mod keep;
#[cfg_attr(not(windows), allow(dead_code))]
mod guess;
mod news;
#[cfg_attr(not(windows), allow(dead_code))]
mod mix;
mod paint;
#[cfg_attr(not(windows), allow(dead_code))]
mod sea;
#[cfg_attr(not(windows), allow(dead_code))]
mod tune;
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
    if std::env::args().nth(1).as_deref() == Some("sea") {
        for (h, n, _) in sea::Hour::ALL {
            let t = std::time::Instant::now();
            for (k, (at, size)) in [((0, 0), (2560, 1440)), ((-1920, 365), (1920, 1080)), ((404, 1440), (1920, 1080))].into_iter().enumerate() {
                let v = sea::paint(h, at, size, 1440.0);
                image::RgbImage::from_raw(size.0, size.1, v).unwrap().save(format!("/tmp/sea-{n}-{k}.png")).unwrap();
            }
            println!("{n}: {:?}", t.elapsed());
        }
        return;
    }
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
    let app = |id: &str, i, open, active| App { id: id.into(), name: id.into(), icon: i, open, active, news: match id { "Discord" => Some(3), "Blender" => Some(0), _ => None } };
    let mut m = Model {
        apps: vec![app("エクスプローラー", Some(icon(255, 200, 80)), 1, false), app("Google Chrome", Some(icon(80, 160, 240)), 2, true), app("Blender", Some(icon(240, 130, 40)), 1, false), app("Discord", Some(icon(110, 110, 240)), 1, false), app("すいすい", None, 0, false), app("Visual Studio Code", Some(icon(40, 140, 210)), 0, false)],
        media: Some(Media { title: "夜明けのドライブ".into(), artist: "架空のバンド".into(), tint: cover.colour(), art: Some(cover), playing: true, rest: false, at: 83.0, len: 214.0 }),
        cpu: 0.41, mem: 0.93, volume: Some((0.45, false)), date: "12/25（金）".into(), time: "22:58".into(), replaced: true, peeking: false, card: None, gpu: Some(0.68), sounds: vec![], items: vec![], pins: vec![], query: String::new(), found: vec![], guess: false, files: vec![], suisui: true, pick: 0, today: (2026, 9, 26), views: vec![], tray: vec![], tray_wait: false,
    };
    let mut n = 0;
    // 3つ目に何か渡すと、後ろの窓が透ける版を、背景なしで書き出す
    let live = std::env::args().nth(2).is_some();
    // 2つ目に壁紙の絵（2560x1440）を渡すと、ガラスで描く
    let wall = std::env::args().nth(1).and_then(|p| image::open(p).ok()).map(|i| i.into_rgb8());
    let back = wall.as_ref().and_then(|w| glass::Back::new(1, w, (w.width() as usize, w.height() as usize), (2560, 1440), glass::Fit::Fill, [0; 3])).map(|b| (glass::Behind { back: std::rc::Rc::new(b), at: (0.0, 0.0), tone: [0.0; 3], fade: 0.0, low: live as u8 as f32, high: live as u8 as f32 }, 430.0));
    let big = |m: &Model| matches!(m.card, Some(Card::Mixer | Card::Calendar | Card::Start | Card::Tray));
    let mut shot = |m: &Model, mouse: Option<(f32, f32)>, wait: f32, s: f32| {
        let mut u = Ui::new();
        u.sync(&m.apps);
        let mut p = tiny_skia::Pixmap::new((1700.0 * s) as u32, ((if big(m) { TALLER } else { TALL }) * s) as u32).unwrap();
        for _ in 0..(wait * 60.0) as u32 {
            text.behind = back.as_ref().map(|b| glass::Behind { at: (b.1, 1440.0 - p.height() as f32), ..b.0.clone() });
            u.frame(m, mouse, 1.0 / 60.0, &mut p, &mut text, s);
        }
        let t = std::time::Instant::now();
        for _ in 0..50 {
            u.frame(m, mouse, 0.0001, &mut p, &mut text, s);
        }
        println!("{n}: {:.2} ms/こま, 押せる場所 {}", t.elapsed().as_secs_f32() * 20.0, u.hits.len());
        if let (Some(w), false) = (&wall, live) {
            let mut o = tiny_skia::Pixmap::new(p.width(), p.height()).unwrap();
            for (i, d) in o.pixels_mut().iter_mut().enumerate() {
                let c = w.get_pixel(430 + i as u32 % p.width(), 1440 - p.height() + i as u32 / p.width());
                *d = tiny_skia::ColorU8::from_rgba(c.0[0], c.0[1], c.0[2], 255).premultiply();
            }
            o.draw_pixmap(0, 0, p.as_ref(), &Default::default(), Default::default(), None);
            p = o;
        }
        p.save_png(format!("/tmp/n{n}.png")).unwrap();
        n += 1;
    };
    let voice = |n: &str, i, v, mute| Voice { key: n.into(), name: n.into(), icon: i, volume: v, mute, live: n != "Blender" };
    m.sounds = vec![
        Sound { id: "a".into(), name: "スピーカー (USB Audio)".into(), volume: 0.36, mute: false, main: true, voices: vec![voice("Vivaldi", Some(icon(240, 80, 80)), 1.0, false), voice("Blender", Some(icon(240, 130, 40)), 0.55, false), voice("システム音", None, 0.3, true)] },
        Sound { id: "b".into(), name: "ヘッドホン (Bluetooth)".into(), volume: 0.62, mute: false, main: false, voices: vec![voice("Discord", Some(icon(110, 110, 240)), 0.8, false)] },
    ];
    let item = |n: &str, i| Item { id: n.into(), name: n.into(), icon: i };
    m.pins = m.apps.iter().map(|a| item(&a.name, a.icon.clone())).collect();
    m.items = (0..40).map(|k| item(["電卓", "メモ帳", "ペイント", "設定", "Blender 5.3", "とても長いアプリの名前です"][k % 6], if k % 6 == 3 { None } else { Some(icon((k * 37 % 200) as u8 + 40, (k * 71 % 200) as u8 + 40, 160)) })).collect();
    shot(&m, None, 6.0, 1.0);
    shot(&m, Some((760.0, 276.0)), 1.0, 1.0);
    m.card = Some(Card::Mixer);
    shot(&m, Some((1190.0, 380.0)), 2.0, 1.0);
    m.card = Some(Card::Calendar);
    shot(&m, None, 2.0, 1.0);
    m.card = Some(Card::Start);
    shot(&m, None, 2.0, 1.0);
    let q = m.query.clone();
    m.card = Some(Card::Windows(m.apps[1].id.clone()));
    m.views = ["作業用BGM - YouTube", "課題の下書き - Google ドキュメント", "nagisa - GitHub"].iter().enumerate().map(|(i, t)| View { hwnd: i as isize + 1, title: t.to_string(), front: i == 1, small: i == 2 }).collect();
    shot(&m, Some((1010.0, 150.0)), 2.0, 1.0);
    m.card = Some(Card::Start);
    m.query = q;
    m.query = "blen".into();
    m.found = vec![4, 10];
    m.files = [("blender_練習", r"D:\CG", true), ("カット03_blend.blend", r"D:\CG\工場ロボット\シーン", false), ("Blender ショートカット一覧.pdf", r"C:\Users\me\Documents\資料", false)].map(|(n, p, dir)| File { it: item(n, Some(if dir { icon(255, 200, 80) } else { icon(200, 210, 220) })), place: p.into(), dir }).to_vec();
    m.pick = 3;
    shot(&m, None, 2.0, 1.0);
    m.query = "cluade".into();
    (m.found, m.guess, m.files, m.pick) = (vec![4], true, vec![], 0);
    shot(&m, None, 2.0, 1.0);
    m.tray = (0..13).map(|k| ui::Behind { it: item(["Discord", "Steam", "Windows Security notification icon"][k % 3], if k == 7 { None } else { Some(icon((k * 67 % 200) as u8 + 40, (k * 31 % 200) as u8 + 40, 190)) }) }).collect();
    m.card = Some(Card::Tray);
    shot(&m, Some((1400.0, 540.0)), 2.0, 1.0);
    m.tray.truncate(3);
    shot(&m, None, 2.0, 1.0);
}
