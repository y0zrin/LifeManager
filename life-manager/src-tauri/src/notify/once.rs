//! 決まった時刻の通知とリマインダーを、Discord にチームで 1 回だけ送る（#590）。
//! アプリを開いている全部の PC で同じ時刻に動くので、予定の時刻から決めた名前の参照（refs/lifemanager/notices/…）を
//! GitHub に作り、作れた PC だけが送る。同じ名前の参照は 1 つしか作れない。ブランチでもタグでもないので、クローンには入らない
use crate::github::client::GitHubClient;
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const PREFIX: &str = "refs/lifemanager/notices/";
/// これより前の予定の参照は消す（長い休みの後に、古いリマインダーを何台かで続けて開いても、2 回送らないだけの日数）
const KEEP_DAYS: i64 = 90;
/// 1 回の片付けで消す数
const SWEEP_MAX: usize = 30;
/// つながらない時に、もう一度試すまでの秒。予定の時刻で名前が決まるので、後から試しても 2 回にはならない
const WAITS: [u64; 7] = [5, 15, 40, 60, 120, 180, 180];

#[derive(Debug, PartialEq)]
enum Answer {
    Send,
    Skip,
    Retry,
}

/// 参照を作った結果から、この PC が送るかを決める。own = 自分だけの Webhook（送るのは自分しかいない）
fn judge(status: u16, body: &str, own: bool) -> Answer {
    let body = body.to_lowercase();
    return match status {
        201 => Answer::Send,
        422 if body.contains("already exists") => Answer::Skip,
        401 | 408 | 429 | 500.. => Answer::Retry,
        403 if body.contains("rate limit") => Answer::Retry,
        // 書き込めない人・使えないリポジトリ。共有の Webhook なら、書き込める人の PC が送る
        _ if own => Answer::Send,
        _ => Answer::Skip,
    };
}

/// 参照の名前。slot は予定の時刻（YYYYMMDD-HHMM）。公開リポジトリでは誰でも見られるので、中身は書かずに短い印にする
fn name(slot: &str, webhook: &str, what: &str) -> String {
    let id = webhook.split_once("/webhooks/").map_or("", |(_, rest)| rest.split('/').next().unwrap_or_default());
    // FNV-1a。アプリのバージョンが違っても同じ値になるように、標準の Hasher は使わない
    let hash = format!("{}\n{}", id, what).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    return format!("{}{}-{:016x}", PREFIX, slot, hash);
}

/// この PC が送ってよいか。つながらなければ 10 分ほど試し、それでも分からなければ送らない
pub async fn claim(client: &GitHubClient, owner: &str, repo: &str, webhook: &str, own: bool, slot: &str, what: &str) -> bool {
    let reference = name(slot, webhook, what);
    for wait in WAITS.iter().map(Some).chain([None]) {
        match make(client, owner, repo, &reference, own).await {
            Ok(Answer::Send) => {
                sweep(client, owner, repo).await;
                return true;
            }
            Ok(Answer::Skip) => return false,
            Ok(Answer::Retry) => {}
            Err(e) => eprintln!("通知を送る PC を決められませんでした: {}", e),
        }
        if let Some(wait) = wait {
            tokio::time::sleep(Duration::from_secs(*wait)).await;
        }
    }
    return false;
}

async fn make(client: &GitHubClient, owner: &str, repo: &str, reference: &str, own: bool) -> Result<Answer, String> {
    let (status, _, body) = client.get_raw(&format!("/repos/{}/{}/commits?per_page=1", owner, repo)).await?;
    let sha = serde_json::from_str::<serde_json::Value>(&body).ok().and_then(|v| v[0]["sha"].as_str().map(|s| s.to_string()));
    let Some(sha) = sha.filter(|_| status == 200) else { return Ok(judge(if status == 200 { 404 } else { status }, &body, own)) };
    let (status, body) = client.create_ref(owner, repo, reference, &sha).await?;
    return Ok(judge(status, &body, own));
}

/// 消してよい参照か（このアプリが作った名前で、予定の日が before より前）
fn old(reference: &str, before: &str) -> bool {
    let Some((date, _)) = reference.strip_prefix(PREFIX).and_then(|rest| rest.split_once('-')) else { return false };
    return date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) && date < before;
}

/// 古い参照を消す（アプリを開いてから、リポジトリごとに 1 回）
async fn sweep(client: &GitHubClient, owner: &str, repo: &str) {
    static DONE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    if !DONE.lock().unwrap_or_else(|e| e.into_inner()).insert(format!("{}/{}", owner, repo)) {
        return;
    }
    let before = (chrono::Local::now() - chrono::Duration::days(KEEP_DAYS)).format("%Y%m%d").to_string();
    let path = format!("/repos/{}/{}/git/matching-refs/{}?per_page=100", owner, repo, PREFIX.trim_start_matches("refs/"));
    let Ok((200, _, body)) = client.get_raw(&path).await else { return };
    let refs: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap_or_default();
    for reference in refs.iter().filter_map(|r| r["ref"].as_str()).filter(|r| old(r, &before)).take(SWEEP_MAX) {
        // ほかの PC が先に消していてもよい
        let _ = client.delete_ref(owner, repo, reference).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pc_that_made_the_ref_sends() {
        let exists = r#"{"message":"Reference already exists","status":"422"}"#;
        for own in [true, false] {
            assert_eq!(judge(201, "{}", own), Answer::Send);
            assert_eq!(judge(422, exists, own), Answer::Skip);
            for (status, body) in [(500, ""), (503, ""), (429, ""), (401, ""), (403, "You have exceeded a secondary rate limit"), (403, "API rate limit exceeded")] {
                assert_eq!(judge(status, body, own), Answer::Retry, "{} {}", status, body);
            }
        }
        // 書き込めない人: 自分だけの Webhook なら送り、共有ならほかの PC に任せる
        for (status, body) in [(403, "Resource not accessible by integration"), (404, "Not Found"), (422, "Object does not exist"), (409, "Git Repository is empty.")] {
            assert_eq!((judge(status, body, true), judge(status, body, false)), (Answer::Send, Answer::Skip), "{}", status);
        }
    }

    #[test]
    fn the_name_is_the_same_on_every_pc() {
        let url = "https://discord.com/api/webhooks/123/secret";
        let a = name("20261225-0900", url, "notice:朝の確認");
        assert!(a.starts_with("refs/lifemanager/notices/20261225-0900-") && !a.contains("secret") && a.is_ascii());
        assert_eq!(a, "refs/lifemanager/notices/20261225-0900-6f917453490b2084");
        // スレッドの指定や、URL の書き方が違っても同じ
        assert_eq!(a, name("20261225-0900", "https://discordapp.com/api/webhooks/123/secret?thread_id=5", "notice:朝の確認"));
        // 時刻・Webhook・通知が違えば、別に送る
        for other in [name("20261226-0900", url, "notice:朝の確認"), name("20261225-0900", "https://discord.com/api/webhooks/124/secret", "notice:朝の確認"), name("20261225-0900", url, "notice:夕方")] {
            assert_ne!(a, other);
        }
    }

    #[test]
    fn only_our_old_refs_are_removed() {
        assert!(old("refs/lifemanager/notices/20260101-0900-abc", "20260926"));
        for keep in ["refs/lifemanager/notices/20260926-0900-abc", "refs/heads/20260101-0900", "refs/lifemanager/notices/x", "refs/lifemanager/notices/abcdefgh-1", "refs/lifemanager/other/20260101-0900-a", "refs/tags/lifemanager/notices/20260101-0900-a"] {
            assert!(!old(keep, "20260926"), "{}", keep);
        }
    }
}
