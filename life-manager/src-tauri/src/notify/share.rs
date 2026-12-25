//! Discord の Webhook の登録と、チームでの共有（#271）。
//! 共有する URL は、非公開のリポジトリの config/discord.yaml に保存する。公開のリポジトリには保存しない（誰でも読めて、書き込めてしまうため）。
//! ほかの設定（offline::config）と違い、送信待ちには並べない（待っている間に、リポジトリが公開に変わることがあるため）。
//! 読んだ URL は資格情報に写しておき、送る時はその写しを使う（コマンドは別のプロセスなので、メモリには持てない）
use super::card;
use super::discord::{self, SendError};
use super::share_file::{file_of, parse, Shared, PATH};
use crate::credential::CredentialEntry;
use crate::github::{client::{is_network_error, GitHubClient}, recent};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::Mutex;

/// 読み直しと書き換えを、同時に行わない（書く前に読んだ物で、書いた後の写しを上書きしないように）
static TURN: Mutex<()> = Mutex::const_new(());

// --- この端末に保存する物 ---

fn own_entry(owner: &str, repo: &str) -> Result<CredentialEntry, String> {
    return CredentialEntry::new("life-manager", &format!("project-discord-{}/{}", owner, repo));
}

fn shared_entry(owner: &str, repo: &str) -> Result<CredentialEntry, String> {
    return CredentialEntry::new("life-manager", &format!("shared-discord-{}/{}", owner, repo));
}

/// この端末だけで使う URL
pub fn own_url(owner: &str, repo: &str) -> Option<String> {
    let url = own_entry(owner, repo).ok()?.get_password().ok()?;
    return Some(url.trim().to_string()).filter(|url| !url.is_empty());
}

/// 共有している Webhook の写し
pub fn shared_copy(owner: &str, repo: &str) -> Option<Shared> {
    return serde_json::from_str(&shared_entry(owner, repo).ok()?.get_password().ok()?).ok();
}

/// 送り先。共有している Webhook があれば、それを使う（つなぎ直した時に、この端末に残った古い URL へ送らないように）
pub fn choose(shared: Option<Shared>, own: Option<String>) -> Option<String> {
    return shared.map(|s| s.url).or(own);
}

pub fn set_own(owner: &str, repo: &str, url: Option<&str>) -> Result<(), String> {
    let entry = own_entry(owner, repo)?;
    match url {
        Some(url) => entry.set_password(url)?,
        // 初めからない時もエラーになるので、結果は見ない
        None => drop(entry.delete_credential()),
    }
    discord::forget_error(owner, repo);
    return Ok(());
}

fn set_copy(owner: &str, repo: &str, shared: Option<&Shared>) -> Result<(), String> {
    let was = shared_copy(owner, repo);
    if was.as_ref() == shared {
        return Ok(());
    }
    let entry = shared_entry(owner, repo)?;
    match shared {
        Some(s) => entry.set_password(&serde_json::to_string(s).map_err(|_| "Discord の設定を保存できませんでした".to_string())?)?,
        None => drop(entry.delete_credential()),
    }
    if was.map(|s| s.url) != shared.map(|s| s.url.clone()) {
        discord::forget_error(owner, repo);
    }
    return Ok(());
}

// --- リポジトリのファイル ---

/// リポジトリの情報から、(非公開か, 書き込めるか)。分からない時は None（非公開とはみなさない）。
/// 組織の全員が読める internal は、非公開に入れない
fn visibility(info: &Value) -> (Option<bool>, bool) {
    let private = info["private"].as_bool().map(|p| p && info["visibility"].as_str().map_or(true, |v| v == "private"));
    return (private, info["permissions"]["push"].as_bool().unwrap_or(false));
}

/// URL をリポジトリに保存してよいか（非公開だと確認できて、書き込める時だけ）
fn can_share(private: Option<bool>, push: bool) -> bool {
    return private == Some(true) && push;
}

/// リポジトリを見た結果
#[derive(Default)]
struct Checked {
    private: Option<bool>,
    push: bool,
    /// 公開のリポジトリに URL が残っている（非公開の時に共有して、後から公開に変えた）
    exposed: Option<Shared>,
}

/// (使う写し, 公開のリポジトリに残っている URL)。file は、ファイルを読めなかった時に None
fn decide(private: Option<bool>, file: Option<Option<Shared>>, copy: Option<Shared>) -> (Option<Shared>, Option<Shared>) {
    return match (private, file) {
        (Some(true), Some(shared)) => (shared, None),
        (Some(true), None) => (copy, None),
        (_, file) => (None, file.flatten()),
    };
}

async fn read_file(client: &GitHubClient, owner: &str, repo: &str) -> Option<Option<Shared>> {
    return match client.get_contents(owner, repo, PATH).await {
        Ok((content, _)) => Some(parse(&content)),
        Err(e) if e.starts_with("HTTP 404") => Some(None),
        Err(_) => None,
    };
}

async fn check(client: &GitHubClient, owner: &str, repo: &str) -> Checked {
    let info: Value = match client.get_repo(owner, repo).await {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(e) => {
            // メンバーから外れた・リポジトリがなくなった。つながらない時は、今の写しを使い続ける
            if e.starts_with("HTTP 404") {
                let _ = set_copy(owner, repo, None);
            }
            return Checked::default();
        }
    };
    let (private, push) = visibility(&info);
    let (copy, exposed) = decide(private, read_file(client, owner, repo).await, shared_copy(owner, repo));
    if let Err(e) = set_copy(owner, repo, copy.as_ref()) {
        eprintln!("共有している Discord の設定を保存できませんでした: {}", e);
    }
    // 誰でも読める URL は、この端末でも使わない
    if exposed.is_some() && exposed.as_ref().map(|s| &s.url) == own_url(owner, repo).as_ref() {
        let _ = set_own(owner, repo, None);
    }
    return Checked { private, push, exposed };
}

/// 共有している Webhook を読み直す（スケジューラと、コマンドで送る前）
pub async fn refresh(client: &GitHubClient, owner: &str, repo: &str) {
    let _turn = TURN.lock().await;
    check(client, owner, repo).await;
}

/// 書き込みのエラーを文にする。GitHub の返事には送った中身が入ることがあるので、番号だけを出す
fn write_error(e: &str) -> String {
    if is_network_error(e) {
        return "GitHub につながらないので、チームで共有する設定を変更できませんでした".to_string();
    }
    if e.starts_with("HTTP 403") || e.starts_with("HTTP 404") {
        return "リポジトリに書き込む権限がないので、チームで共有する設定を変更できません".to_string();
    }
    let status = e.strip_prefix("HTTP ").and_then(|s| s.get(..3)).filter(|s| s.bytes().all(|b| b.is_ascii_digit())).unwrap_or("-");
    return format!("チームで共有する設定を、リポジトリに保存できませんでした（HTTP {}）", status);
}

/// リポジトリのファイルを書き換える。shared が Some なら、書く直前に非公開かどうかを確認する
async fn write(client: &GitHubClient, owner: &str, repo: &str, shared: Option<&Shared>) -> Result<(), String> {
    for last in [false, true] {
        if shared.is_some() {
            let info = client.get_repo(owner, repo).await.map_err(|e| write_error(&e))?;
            let (private, push) = visibility(&serde_json::from_str(&info).unwrap_or_default());
            if !can_share(private, push) {
                return Err(if private == Some(true) { write_error("HTTP 403") } else { "リポジトリが非公開だと確認できないので、Webhook の URL を保存しませんでした".to_string() });
            }
        }
        let sha = match client.get_contents(owner, repo, PATH).await {
            Ok((_, sha)) => Some(sha),
            Err(e) if e.starts_with("HTTP 404") => None,
            Err(e) => return Err(write_error(&e)),
        };
        if shared.is_none() && sha.is_none() {
            return Ok(());
        }
        let (content, message) = file_of(shared);
        match client.put_contents(owner, repo, PATH, &content, message, sha).await {
            Ok(_) => return Ok(()),
            Err(e) if !last && recent::is_stale_write(&e) => tokio::time::sleep(Duration::from_millis(1500)).await,
            Err(e) => return Err(write_error(&e)),
        }
    }
    return Ok(());
}

// --- 画面から使う物 ---

/// 今のつなぎ先（設定 → 通知 の Discord のカード）。URL は返さない
pub async fn connection(client: Option<&GitHubClient>, owner: &str, repo: &str) -> Value {
    let checked = {
        let _turn = TURN.lock().await;
        match client {
            Some(c) => check(c, owner, repo).await,
            None => Checked::default(),
        }
    };
    let shared = shared_copy(owner, repo);
    let source = if shared.is_some() { "shared" } else if own_url(owner, repo).is_some() { "own" } else { "none" };
    let by = shared.as_ref().map(|s| s.by.clone());
    let url = choose(shared, own_url(owner, repo));
    let (found, leaked) = tokio::join!(
        async { match &url { Some(u) => Some(discord::look_up(u).await), None => None } },
        // Discord で削除してあれば、もう誰も書き込めないので、何も出さない
        async { match &checked.exposed { Some(s) => !matches!(discord::look_up(&s.url).await, Err(SendError::Gone)), None => false } },
    );
    let place = found.as_ref().and_then(|f| f.as_ref().ok());
    return json!({
        "source": source,
        "by": by,
        "name": place.map(|p| &p.name),
        "link": place.and_then(|p| p.link.as_ref()),
        "gone": matches!(found, Some(Err(SendError::Gone))),
        "private": checked.private,
        "can_write": checked.push,
        "can_share": can_share(checked.private, checked.push),
        "exposed": leaked,
    });
}

/// 貼られた URL を確認して、保存して、テストの通知を送る。client を渡すと、チームで共有する
pub async fn connect(share_with: Option<(&GitHubClient, &str)>, owner: &str, repo: &str, text: &str) -> Result<(), String> {
    let url = discord::clean_webhook(text).ok_or_else(|| SendError::BadUrl.to_string())?;
    discord::look_up(&url).await.map_err(|e| e.to_string())?;
    match share_with {
        Some((client, login)) => share(client, login, owner, repo, url.clone()).await?,
        None => set_own(owner, repo, Some(&url))?,
    }
    return discord::send_now(&url, card::TEST_TEXT).await;
}

async fn share(client: &GitHubClient, login: &str, owner: &str, repo: &str, url: String) -> Result<(), String> {
    let _turn = TURN.lock().await;
    let shared = Shared { url, by: login.to_string() };
    write(client, owner, repo, Some(&shared)).await?;
    set_copy(owner, repo, Some(&shared))?;
    // 送り先はリポジトリの方になるので、この端末の分は残さない（解除した後に、また使われないように）
    return set_own(owner, repo, None);
}

/// この端末に保存している URL を、チームで共有する
pub async fn share_own(client: &GitHubClient, login: &str, owner: &str, repo: &str) -> Result<(), String> {
    let url = own_url(owner, repo).ok_or(discord::NOT_CONNECTED)?;
    return share(client, login, owner, repo, url).await;
}

/// 解除する。共有している時は、チームの全員の通知が止まる
pub async fn disconnect(client: Option<&GitHubClient>, owner: &str, repo: &str) -> Result<(), String> {
    let _turn = TURN.lock().await;
    if shared_copy(owner, repo).is_some() {
        write(client.ok_or(discord::NOT_CONNECTED)?, owner, repo, None).await?;
        set_copy(owner, repo, None)?;
    }
    return set_own(owner, repo, None);
}

/// 公開のリポジトリに URL が残っている Webhook を、Discord から削除する（ファイルを消しても、履歴から読めるため）
pub async fn delete_exposed(client: &GitHubClient, owner: &str, repo: &str) -> Result<(), String> {
    let _turn = TURN.lock().await;
    let checked = check(client, owner, repo).await;
    let Some(shared) = checked.exposed else { return Ok(()) };
    match discord::remove(&shared.url).await {
        Ok(()) | Err(SendError::Gone) => {}
        Err(e) => return Err(e.to_string()),
    }
    // 書き込めない人が削除した時は、ファイルが残る。URL はもう使えないので、そのままでよい
    if checked.push {
        let _ = write(client, owner, repo, None).await;
    }
    return Ok(());
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://discord.com/api/webhooks/123/abc-DEF_9";

    fn shared(url: &str) -> Shared {
        return Shared { url: url.to_string(), by: "sato-taro".to_string() };
    }

    #[test]
    fn only_a_private_repository_gets_the_url() {
        let see = |v: Value| visibility(&v);
        let push = json!({ "push": true });
        assert_eq!(see(json!({ "private": true, "visibility": "private", "permissions": push })), (Some(true), true));
        assert_eq!(see(json!({ "private": true, "permissions": push })), (Some(true), true));
        assert_eq!(see(json!({ "private": false, "visibility": "public", "permissions": push })), (Some(false), true));
        // 組織の全員が読める
        assert_eq!(see(json!({ "private": true, "visibility": "internal", "permissions": push })), (Some(false), true));
        assert_eq!(see(json!({ "private": true, "visibility": "private" })), (Some(true), false));
        assert_eq!(see(Value::Null), (None, false));

        assert!(can_share(Some(true), true));
        for (private, push) in [(Some(true), false), (Some(false), true), (None, true), (None, false)] {
            assert!(!can_share(private, push));
        }
    }

    #[test]
    fn a_public_repository_is_never_used() {
        let (a, b) = (shared(URL), shared("https://discord.com/api/webhooks/9/z"));
        let is = |got: (Option<Shared>, Option<Shared>), copy: Option<&Shared>, exposed: Option<&Shared>| got.0.as_ref() == copy && got.1.as_ref() == exposed;
        // 非公開: リポジトリの物を使う。読めなかった時は、前の写しを使い続ける
        assert!(is(decide(Some(true), Some(Some(a.clone())), Some(b.clone())), Some(&a), None));
        assert!(is(decide(Some(true), Some(None), Some(b.clone())), None, None));
        assert!(is(decide(Some(true), None, Some(b.clone())), Some(&b), None));
        // 公開・分からない: 使わない
        for private in [Some(false), None] {
            assert!(is(decide(private, Some(Some(a.clone())), Some(b.clone())), None, Some(&a)));
            assert!(is(decide(private, Some(None), Some(b.clone())), None, None));
            assert!(is(decide(private, None, Some(b.clone())), None, None));
        }
    }

    #[test]
    fn the_shared_webhook_comes_first() {
        let own = || Some("https://discord.com/api/webhooks/9/z".to_string());
        assert!(choose(Some(shared(URL)), own()).as_deref() == Some(URL));
        assert!(choose(None, own()) == own());
        assert!(choose(None, None).is_none());
    }

    #[test]
    fn errors_do_not_contain_the_url() {
        let body = format!("HTTP 422 Unprocessable Entity: {{\"message\":\"Secret detected {}\"}}", URL);
        assert_eq!(write_error(&body), "チームで共有する設定を、リポジトリに保存できませんでした（HTTP 422）");
        for e in [body.as_str(), URL, "HTTP 403 Forbidden: x", "HTTP 404 Not Found: x"] {
            assert!(!write_error(e).contains("webhooks/123") && !write_error(e).contains("abc-DEF_9"));
        }
    }
}
