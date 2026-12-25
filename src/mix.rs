//! 音量の一覧をそろえる計算。Windowsには触らないので、単体で確かめられる。
//!
//! Windowsは、ある出口で一度も鳴っていないアプリの音量を持っていない。
//! そこで「約束」を覚えておき、アプリがその出口で鳴り始めたときに1回だけ伝える。
//! そのあとはWindows自身が覚えてくれる。

#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub key: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    /// 今その出口につながっているか。false なら、次に鳴ったときのための約束
    pub live: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    pub main: bool,
    pub voices: Vec<Voice>,
}
/// まだ鳴っていないアプリに、先に決めておいた音量
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub out: String,
    pub key: String,
    pub volume: f32,
    pub mute: bool,
}

pub const SYSTEM: &str = "system";

/// どの出口にも、同じアプリが同じ順で並ぶようにする
pub fn fill(outs: &mut [Out], wishes: &[Wish]) {
    let mut all: Vec<(String, String)> = vec![];
    for v in outs.iter().flat_map(|o| &o.voices) {
        if !all.iter().any(|a| a.0 == v.key) {
            all.push((v.key.clone(), v.name.clone()));
        }
    }
    all.sort_by_key(|(k, n)| (k == SYSTEM, n.to_lowercase(), k.clone()));
    for o in outs {
        let mut have = std::mem::take(&mut o.voices);
        o.voices = all.iter().map(|(key, name)| match have.iter().position(|v| v.key == *key) {
            Some(i) => have.swap_remove(i),
            None => {
                let w = wishes.iter().find(|w| w.out == o.id && w.key == *key);
                Voice { key: key.clone(), name: name.clone(), volume: w.map_or(1.0, |w| w.volume), mute: w.is_some_and(|w| w.mute), live: false }
            }
        }).collect();
    }
}
/// 約束を書き換える。なければ作る
pub fn wish(all: &mut Vec<Wish>, out: &str, key: &str, change: impl FnOnce(&mut Wish)) {
    let i = all.iter().position(|w| w.out == out && w.key == key).unwrap_or_else(|| {
        all.push(Wish { out: out.into(), key: key.into(), volume: 1.0, mute: false });
        all.len() - 1
    });
    change(&mut all[i]);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(k: &str, vol: f32) -> Voice {
        Voice { key: k.into(), name: k.to_uppercase(), volume: vol, mute: false, live: true }
    }
    fn o(id: &str, voices: Vec<Voice>) -> Out {
        Out { id: id.into(), name: id.into(), volume: 0.5, mute: false, main: false, voices }
    }
    #[test]
    fn same_everywhere() {
        let mut outs = vec![o("spk", vec![v(SYSTEM, 0.3), v("discord", 1.0), v("blender", 0.36)]), o("ear", vec![v("vivaldi", 0.33)]), o("tv", vec![])];
        let mut w = vec![];
        wish(&mut w, "ear", "discord", |w| w.volume = 0.4);
        wish(&mut w, "ear", "discord", |w| w.mute = true);
        assert_eq!(w.len(), 1);
        fill(&mut outs, &w);
        for o in &outs {
            assert_eq!(o.voices.iter().map(|v| v.key.as_str()).collect::<Vec<_>>(), ["blender", "discord", "vivaldi", SYSTEM]);
        }
        // 鳴っているものの音量は変えない
        assert_eq!((outs[0].voices[0].volume, outs[0].voices[0].live), (0.36, true));
        assert_eq!((outs[1].voices[1].volume, outs[1].voices[1].mute, outs[1].voices[1].live), (0.4, true, false));
        assert_eq!((outs[1].voices[2].volume, outs[1].voices[2].live), (0.33, true));
        assert_eq!(outs[2].voices[0].volume, 1.0);
    }
}
