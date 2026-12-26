//! 新着の印の、「どのアプリの、何件か」の判断だけの部分。Windowsには触らない。

/// 窓の名前の頭にある「(3) 」を、読んでいない数とみなす。Discordなどがこう書く
pub fn count(title: &str) -> u32 {
    let Some((n, rest)) = title.trim_start().strip_prefix('(').and_then(|t| t.split_once(')')) else { return 0 };
    let n = n.strip_suffix('+').unwrap_or(n);
    if n.len() > 4 || !rest.starts_with(' ') || !n.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    n.parse().unwrap_or(0)
}
/// ブラウザーの窓の名前は、開いているページのもの。そのアプリの新着ではない
pub fn browser(id: &str) -> bool {
    let l = id.to_lowercase();
    ["vivaldi", "chrome", "msedge", "firefox", "brave", "opera", "\\arc", "zen.exe"].iter().any(|b| l.contains(b))
}
/// 通知の送り主（from は com.squirrel.Discord.Discord のような名乗り）が、このアプリか
pub fn fits(from: &str, name: &str, app: &str, title: &str) -> bool {
    let flat = |s: &str| s.to_lowercase().replace(' ', "");
    let (f, t) = (from.to_lowercase(), flat(title));
    if !f.is_empty() && f == app.to_lowercase() {
        return true;
    }
    !t.is_empty() && (flat(name) == t || t.chars().count() > 2 && f.split(['.', '!', '_', '\\', '/']).any(|p| p == t))
}
/// 印の中に書く文字。0は、数が分からないので点だけ
pub fn mark(n: u32) -> String {
    match n {
        0 => String::new(),
        1..=99 => n.to_string(),
        _ => "99+".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts() {
        for (t, n) in [("(3) Discord | #作業 | サーバー", 3), ("(99+) Slack", 99), ("Discord", 0), ("(仮) 企画書.docx", 0), ("(1)企画書.txt", 0), ("(2026", 0), ("(12345) x", 0), ("()", 0), ("", 0)] {
            assert_eq!(count(t), n, "{t}");
        }
    }
    #[test]
    fn owners() {
        let d = r"c:\users\me\appdata\local\discord\update.exe";
        assert!(fits("com.squirrel.Discord.Discord", "Discord", d, "Discord"));
        assert!(fits("com.squirrel.Discord.Discord", "", d, "Discord"));
        assert!(!fits("com.squirrel.DiscordCanary.DiscordCanary", "Discord Canary", d, "Discord"));
        assert!(fits("com.squirrel.slack.slack", "", "x", "Slack"));
        assert!(fits("Vivaldi.ABCDEF", "", r"c:\vivaldi.exe", "Vivaldi"));
        assert!(fits("MSTeams_8wekyb3d8bbwe!MSTeams", "", "MSTeams_8wekyb3d8bbwe!MSTeams", "Microsoft Teams"));
        assert!(!fits("Windows.SystemToast.SecurityAndMaintenance", "セキュリティとメンテナンス", d, "Discord"));
        assert!(!fits("", "", "", ""));
    }
    #[test]
    fn marks() {
        assert_eq!([0, 1, 99, 100].map(mark), ["", "1", "99", "99+"]);
    }
}
