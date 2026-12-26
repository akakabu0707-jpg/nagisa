//! Windowsの通知が届いたことを知る。見るのは「どのアプリからか」だけで、中身は読まない。
//! 許可がない、使えないPCでは何もしない。通知を消したり、変えたりもしない。
use super::feeds::News;
use std::collections::HashSet;
use std::time::Duration;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::UI::Notifications::Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::NotificationKinds;

/// 届いた通知。送り主の名乗りと、名前
#[derive(Debug)]
pub struct Note {
    pub from: String,
    pub name: String,
}
fn listener() -> windows::core::Result<Option<Listener>> {
    let l = Listener::Current()?;
    let ok = match l.GetAccessStatus()? {
        Access::Unspecified => l.RequestAccessAsync()?.join()?,
        a => a,
    };
    Ok((ok == Access::Allowed).then_some(l))
}
/// `known` にないものだけ、送り主を調べて返す。`known` は今あるものに置き換わる
fn fresh(l: &Listener, known: &mut HashSet<u32>) -> windows::core::Result<Vec<Note>> {
    let v = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut now = HashSet::new();
    let mut new = vec![];
    for i in 0..v.Size()?.min(500) {
        let Ok(n) = v.GetAt(i) else { continue };
        let Ok(id) = n.Id() else { continue };
        now.insert(id);
        if !known.contains(&id) {
            let a = n.AppInfo();
            let from = a.as_ref().ok().and_then(|a| a.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
            let name = a.ok().and_then(|a| a.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default();
            new.push(Note { from, name });
        }
    }
    *known = now;
    Ok(new)
}

pub fn thread(tell: impl Fn(News) + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // 始まったばかりの忙しいときを避ける
        std::thread::sleep(Duration::from_secs(3));
        let mut said = String::new();
        let mut known = HashSet::new();
        let mut first = true;
        loop {
            let r = listener().and_then(|l| match l {
                Some(l) => fresh(&l, &mut known).map(Some),
                None => Ok(None),
            });
            let state = match &r {
                Ok(Some(_)) => "受け取れます".to_string(),
                Ok(None) => "許可がないので使いません（設定 > プライバシーとセキュリティ > 通知）".into(),
                Err(e) => format!("使えません（{e}）"),
            };
            if state != said {
                super::conf::log(&format!("通知の新着: {state}"));
                said = state;
            }
            match r {
                Ok(Some(v)) => {
                    // 始める前からあったものは、新着ではない
                    if !std::mem::take(&mut first) && !v.is_empty() {
                        tell(News::Notes(v));
                    }
                    std::thread::sleep(Duration::from_millis(1500));
                }
                // だめなPCで、聞き続けて重くしない。あとで許可されたら使えるように、たまに見る
                _ => std::thread::sleep(Duration::from_secs(60)),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 使えないWindowsでも、エラーを返すだけで落ちない
    #[test]
    fn listens() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        println!("通知の許可: {:?}", Listener::Current().and_then(|l| l.GetAccessStatus()));
        let l = match listener() {
            Ok(Some(l)) => l,
            e => return println!("通知: 使えません {:?}", e.map(|_| ())),
        };
        let mut known = HashSet::new();
        println!("通知、はじめ: {:?}", fresh(&l, &mut known));
        let ps = r#"[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime];$x=[Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(0);$x.GetElementsByTagName('text').Item(0).InnerText='test';[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($x));Start-Sleep 1"#;
        let o = std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", ps]).output();
        println!("送る: {:?}", o.map(|o| (o.status.code(), String::from_utf8_lossy(&o.stderr).chars().take(300).collect::<String>())));
        std::thread::sleep(Duration::from_secs(2));
        println!("通知、送ったあと: {:?}", fresh(&l, &mut known));
        println!("通知、もう一度: {:?}", fresh(&l, &mut known));
    }
}
