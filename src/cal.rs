//! こよみ。月の並びと、日本の祝日。通信せずに計算で出す。

/// 0が日曜日
pub fn weekday(y: i32, m: i32, d: i32) -> i32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    (y + y / 4 - y / 100 + y / 400 + t[(m - 1) as usize] + d).rem_euclid(7)
}
pub fn days(y: i32, m: i32) -> i32 {
    match m {
        2 => 28 + (y % 4 == 0 && y % 100 != 0 || y % 400 == 0) as i32,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
pub fn shift(y: i32, m: i32, by: i32) -> (i32, i32) {
    let n = y * 12 + m - 1 + by;
    (n.div_euclid(12), n.rem_euclid(12) + 1)
}
fn nth_monday(y: i32, m: i32, n: i32) -> i32 {
    1 + (8 - weekday(y, m, 1)) % 7 + (n - 1) * 7
}
fn plain(y: i32, m: i32, d: i32) -> Option<&'static str> {
    // 春分・秋分は、2099年まで使える近似式
    let sun = |base: f64| (base + 0.242194 * (y - 1980) as f64).floor() as i32 - (y - 1980) / 4;
    Some(match (m, d) {
        (1, 1) => "元日",
        (1, _) if d == nth_monday(y, 1, 2) => "成人の日",
        (2, 11) => "建国記念の日",
        (2, 23) => "天皇誕生日",
        (3, _) if d == sun(20.8431) => "春分の日",
        (4, 29) => "昭和の日",
        (5, 3) => "憲法記念日",
        (5, 4) => "みどりの日",
        (5, 5) => "こどもの日",
        (7, _) if d == nth_monday(y, 7, 3) => "海の日",
        (8, 11) => "山の日",
        (9, _) if d == nth_monday(y, 9, 3) => "敬老の日",
        (9, _) if d == sun(23.2488) => "秋分の日",
        (10, _) if d == nth_monday(y, 10, 2) => "スポーツの日",
        (11, 3) => "文化の日",
        (11, 23) => "勤労感謝の日",
        _ => return None,
    })
}
/// 今の決まり（2022年以降）での祝日
pub fn holiday(y: i32, m: i32, d: i32) -> Option<&'static str> {
    if !(2022..2100).contains(&y) || d < 1 || d > days(y, m) {
        return None;
    }
    if let Some(n) = plain(y, m, d) {
        return Some(n);
    }
    // 日曜日の祝日のあと、最初の祝日でない日
    let mut k = d - 1;
    while k >= 1 && plain(y, m, k).is_some() {
        if weekday(y, m, k) == 0 {
            return Some("振替休日");
        }
        k -= 1;
    }
    // 祝日にはさまれた日
    (d > 1 && d < days(y, m) && plain(y, m, d - 1).is_some() && plain(y, m, d + 1).is_some()).then_some("国民の休日")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_days() {
        assert_eq!(weekday(2026, 12, 26), 6);
        assert_eq!(days(2028, 2), 29);
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2027, 1, -1), (2026, 12));
        // 2026年: 5/3が日曜なので5/6が振替、9/21敬老 9/22国民の休日 9/23秋分
        for (m, d, n) in [(1, 12, "成人の日"), (3, 20, "春分の日"), (5, 6, "振替休日"), (7, 20, "海の日"), (9, 21, "敬老の日"), (9, 22, "国民の休日"), (9, 23, "秋分の日"), (10, 12, "スポーツの日")] {
            assert_eq!(holiday(2026, m, d), Some(n), "{m}/{d}");
        }
        for (m, d, n) in [(1, 11, "成人の日"), (3, 21, "春分の日"), (3, 22, "振替休日"), (7, 19, "海の日"), (9, 20, "敬老の日"), (9, 23, "秋分の日")] {
            assert_eq!(holiday(2027, m, d), Some(n), "{m}/{d}");
        }
        assert_eq!(holiday(2026, 12, 25), None);
    }
}
