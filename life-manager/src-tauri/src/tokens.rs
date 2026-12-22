//! GitHub のトークン（いつものトークンと、プロジェクト専用のトークン）をしまう・取り出す。
//! プロジェクトで使うトークンは「専用 → いつもの」の順に探す（画面・スケジューラで同じ決まりを使う）。
//! 「GitHub でログイン」の鍵は 8 時間で切れるので、期限と更新の鍵も別にしまい、期限が近づいたら新しくする
use crate::credential::CredentialEntry as Entry;
use crate::github::auth;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "life-manager";
const DEFAULT_KEY: &str = "github-token";
/// 「GitHub でログイン」でもらった鍵の期限と、更新の鍵（鍵そのものは DEFAULT_KEY）
const LOGIN_KEY: &str = "github-login";
/// この PC で使う期限が来て、鍵を消した（次の最初の画面で知らせる）
const EXPIRED_NOTICE_KEY: &str = "login-expired";
/// 最後に鍵を新しくしようとした記録（鍵そのものは入れない）
const REFRESH_NOTE_KEY: &str = "login-refresh-note";

/// ログインの鍵をしまう場所の名前の組（鍵・ログインの記録・新しくしようとした記録）。
/// アプリとコマンド（lifemanager。#308）で分ける。更新の鍵は使うたびに替わるので、同じ鍵を使うと、
/// 片方が新しくしたときに、もう片方のログインが切れてしまう
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    token: &'static str,
    login: &'static str,
    note: &'static str,
}

impl Slot {
    /// アプリ（今までどおりの名前）
    pub const APP: Slot = Slot { token: DEFAULT_KEY, login: LOGIN_KEY, note: REFRESH_NOTE_KEY };
    /// コマンド（lifemanager・lm）
    pub const CLI: Slot = Slot { token: "cli-token", login: "cli-login", note: "cli-refresh-note" };

    /// 鍵
    pub fn token(self) -> Option<String> {
        read(self.token)
    }

    /// ほかのプロセスと、鍵を新しくする順番を待つ（離すと終わる）。コマンドは同時に何回も実行されることがあるので取る。
    /// アプリは 1 つしか動かない（single-instance）ので取らない
    fn wait_other_processes(self) -> Option<std::fs::File> {
        if self != Slot::CLI {
            return None;
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(std::env::temp_dir().join("lifemanager-cli.lock"))
            .ok()?;
        file.lock().ok()?;
        Some(file)
    }
}

fn project_key(owner: &str, repo: &str) -> String {
    format!("project-token-{}/{}", owner, repo)
}

fn read(key: &str) -> Option<String> {
    Entry::new(SERVICE, key).ok()?.get_password().ok().filter(|t| !t.is_empty())
}

fn write(key: &str, value: &str) -> Result<(), String> {
    Entry::new(SERVICE, key)?.set_password(value)
}

fn delete(key: &str) {
    if let Ok(entry) = Entry::new(SERVICE, key) {
        let _ = entry.delete_credential();
    }
}

/// いつものトークン
pub fn default_token() -> Option<String> {
    read(DEFAULT_KEY)
}

/// プロジェクト専用のトークン
pub fn project_token(owner: &str, repo: &str) -> Option<String> {
    read(&project_key(owner, repo))
}

/// プロジェクトで使うトークン（専用 → いつもの）
pub fn token_for(owner: &str, repo: &str) -> Option<String> {
    if !owner.is_empty() && !repo.is_empty() {
        if let Some(t) = project_token(owner, repo) {
            return Some(t);
        }
    }
    default_token()
}

/// いつものトークンを、貼ったトークンにする（ログインの期限の記録は消す）
pub fn set_default(token: &str) -> Result<(), String> {
    write(DEFAULT_KEY, token)?;
    delete(LOGIN_KEY);
    Ok(())
}

/// いつものトークン（ログインなら、期限と更新の鍵も）を消す
pub fn clear_default() {
    clear(Slot::APP);
}

/// その場所の鍵・ログインの記録・新しくしようとした記録を消す
pub fn clear(slot: Slot) {
    delete(slot.token);
    delete(slot.login);
    delete(slot.note);
}

pub fn set_project(owner: &str, repo: &str, token: &str) -> Result<(), String> {
    write(&project_key(owner, repo), token)
}

pub fn clear_project(owner: &str, repo: &str) {
    delete(&project_key(owner, repo));
}

/// 今開いているプロジェクト（まだ決めていなければ None）
pub fn active_project() -> Option<(String, String)> {
    let owner = read("github-owner")?;
    let repo = read("github-repo")?;
    Some((owner, repo))
}

/// 今開いているプロジェクトで使うトークン
pub fn active_token() -> Option<String> {
    match active_project() {
        Some((owner, repo)) => token_for(&owner, &repo),
        None => default_token(),
    }
}

// --- 「GitHub でログイン」の鍵の期限 ---

/// ログインでもらった鍵の期限と、更新の鍵
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoginRecord {
    /// 鍵が切れる時（UNIX 秒）。切れない鍵なら None
    pub expires_at: Option<i64>,
    /// 鍵を新しくするための鍵
    pub refresh_token: Option<String>,
    /// 更新の鍵が切れる時（UNIX 秒）
    pub refresh_expires_at: Option<i64>,
    /// この PC で使う期限（UNIX 秒）。過ぎたら鍵を消して、ログインし直してもらう
    pub valid_until: Option<i64>,
}

/// 今の鍵をどうするか
#[derive(Debug, Clone, PartialEq)]
pub enum Freshness {
    /// そのまま使える
    Use,
    /// 期限が近いので、新しくする
    Refresh,
    /// この PC の期限が過ぎたか、新しくできない（ログインし直し）
    Expired,
}

/// 鍵の期限の、これだけ前には新しくする（秒）
const REFRESH_MARGIN: i64 = 600;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// 期限を見て、今の鍵をどうするかを決める
pub fn freshness(record: &LoginRecord, now: i64) -> Freshness {
    if record.valid_until.is_some_and(|v| now >= v) {
        return Freshness::Expired;
    }
    match record.expires_at {
        Some(at) if now + REFRESH_MARGIN >= at => {
            let refreshable = record.refresh_token.is_some() && record.refresh_expires_at.is_none_or(|r| now < r);
            if refreshable {
                Freshness::Refresh
            } else if now < at {
                // 新しくはできないが、まだ切れていない
                Freshness::Use
            } else {
                Freshness::Expired
            }
        }
        _ => Freshness::Use,
    }
}

/// ログインの記録（ログインしていない・トークンを貼ったときは None）
pub fn login_record() -> Option<LoginRecord> {
    login_record_in(Slot::APP)
}

fn login_record_in(slot: Slot) -> Option<LoginRecord> {
    serde_json::from_str(&read(slot.login)?).ok()
}

/// この PC で使う期限（UNIX 秒）
pub fn login_valid_until() -> Option<i64> {
    login_record()?.valid_until
}

fn record_of(tokens: &auth::Tokens, now: i64, valid_until: Option<i64>) -> LoginRecord {
    LoginRecord {
        expires_at: tokens.expires_in.map(|s| now + s as i64),
        refresh_token: tokens.refresh_token.clone(),
        refresh_expires_at: tokens.refresh_token_expires_in.map(|s| now + s as i64),
        valid_until,
    }
}

fn save_record(slot: Slot, tokens: &auth::Tokens, record: &LoginRecord) -> Result<(), String> {
    write(slot.token, &tokens.access_token)?;
    write(slot.login, &serde_json::to_string(record).map_err(|e| e.to_string())?)
}

/// ログインでもらった鍵を、いつものトークンとしてしまう。days は、この PC で使う日数（None なら決めない）
pub fn save_login(tokens: &auth::Tokens, days: Option<u32>) -> Result<(), String> {
    save_login_in(Slot::APP, tokens, days)
}

/// ログインでもらった鍵を、その場所にしまう
pub fn save_login_in(slot: Slot, tokens: &auth::Tokens, days: Option<u32>) -> Result<(), String> {
    let now = now();
    if slot == Slot::APP {
        delete(EXPIRED_NOTICE_KEY);
    }
    delete(slot.note);
    save_record(slot, tokens, &record_of(tokens, now, days.map(|d| now + d as i64 * 86400)))
}

/// 期限が来て鍵を消したことを、1 回だけ知らせる
pub fn take_expired_notice() -> bool {
    let had = read(EXPIRED_NOTICE_KEY).is_some();
    delete(EXPIRED_NOTICE_KEY);
    had
}

fn expire_login(slot: Slot) {
    clear(slot);
    // 次の最初の画面で知らせるのは、アプリのログインだけ（コマンドは、そのときのエラーで知らせる）
    if slot == Slot::APP {
        let _ = write(EXPIRED_NOTICE_KEY, "1");
    }
}

/// 新しくするのは 1 つずつ（画面とスケジューラが同時に新しくして、更新の鍵を無駄にしないように）
static REFRESHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// いつものトークン。ログインの鍵なら、期限が近ければ新しくしてから返す（この PC の期限が過ぎていたら消して None）
pub async fn fresh_default() -> Option<String> {
    fresh_in(Slot::APP).await
}

/// その場所の鍵。期限が近ければ新しくしてから返す（期限が過ぎていたら消して None）
pub async fn fresh_in(slot: Slot) -> Option<String> {
    let Some(record) = login_record_in(slot) else { return slot.token() };
    if freshness(&record, now()) == Freshness::Use {
        return slot.token();
    }
    let _guard = REFRESHING.lock().await;
    let _other = slot.wait_other_processes();
    // 待っているあいだに、ほかで新しくした・消したかもしれない
    let record = login_record_in(slot)?;
    match freshness(&record, now()) {
        Freshness::Use => slot.token(),
        Freshness::Expired => {
            expire_login(slot);
            None
        }
        Freshness::Refresh => match refresh_now(slot, &record, "due", true).await {
            Refreshed::New(token) => Some(token),
            Refreshed::Rejected => None,
            // 通信できないときは今の鍵のまま（まだ切れていなければ使える。オフラインなら送信待ちになる）
            Refreshed::Network | Refreshed::Missing => slot.token(),
        },
    }
}

/// ログインの鍵が GitHub に断られた（401）とき。鍵は期限の前でも、アプリの権限が変わった・取り消された、などで使えなくなることがある。
/// ほかで新しくしていればそれを、まだなら更新の鍵で新しくして返す（送り直す鍵）。新しくできなければ None
/// （更新の鍵も断られたら、ログインの鍵を消す＝ログインし直し）
pub async fn recover_rejected(used: &str) -> Option<String> {
    recover_rejected_in(Slot::APP, used).await
}

/// recover_rejected の、場所を選べる形
pub async fn recover_rejected_in(slot: Slot, used: &str) -> Option<String> {
    let _guard = REFRESHING.lock().await;
    let _other = slot.wait_other_processes();
    let current = slot.token()?;
    if current != used {
        return Some(current);
    }
    let Some(record) = login_record_in(slot) else {
        // ログインの鍵なのに記録がない（新しくできない）。わけを残す（何度も書かない）
        if kind_of(used) == "app" && last_refresh_in(slot).is_none_or(|n| n.result != "no_record") {
            note_refresh(slot, "rejected", "no_record", None);
        }
        return None;
    };
    // 新しくしたばかりの鍵も断られたなら、何度も新しくしない
    if last_refresh_in(slot).is_some_and(|n| n.result == "ok" && now() - n.at < 60) {
        return None;
    }
    match refresh_now(slot, &record, "rejected", true).await {
        Refreshed::New(token) => Some(token),
        _ => None,
    }
}

/// 今すぐ鍵を新しくしてみる（設定 → トークン の「今すぐ新しくしてみる」。8 時間を待たずに、新しくできるかを確かめる）。
/// 新しくできなくても、今の鍵は期限まで使えるので、ログインの鍵は消さない
pub async fn refresh_login_now() -> Result<RefreshNote, String> {
    refresh_login_now_in(Slot::APP).await
}

/// refresh_login_now の、場所を選べる形（コマンドの status --refresh）
pub async fn refresh_login_now_in(slot: Slot) -> Result<RefreshNote, String> {
    let _guard = REFRESHING.lock().await;
    let _other = slot.wait_other_processes();
    let record = login_record_in(slot).ok_or("「GitHub でログイン」の鍵ではないので、新しくできません")?;
    refresh_now(slot, &record, "manual", false).await;
    last_refresh_in(slot).ok_or_else(|| "結果を読めませんでした".to_string())
}

enum Refreshed {
    New(String),
    /// 更新の鍵も断られた（ログインの鍵を消した）
    Rejected,
    /// GitHub に届かなかった
    Network,
    /// 更新の鍵がない
    Missing,
}

/// 更新の鍵で新しくして、しまう（REFRESHING を持っているときに呼ぶ）。why は、なぜ新しくするか（due: 期限が近い / rejected: 断られた / manual: 手で）。
/// expire が true なら、更新の鍵も断られたときにログインの鍵を消す（ログインし直し）
async fn refresh_now(slot: Slot, record: &LoginRecord, why: &str, expire: bool) -> Refreshed {
    let Some(refresh_token) = record.refresh_token.clone() else {
        note_refresh(slot, why, "no_refresh", None);
        return Refreshed::Missing;
    };
    match auth::refresh(&refresh_token).await {
        Ok(tokens) => {
            let saved = save_record(slot, &tokens, &record_of(&tokens, now(), record.valid_until));
            note_refresh(slot, why, "ok", saved.err().map(|e| format!("新しい鍵をしまえませんでした: {}", e)));
            Refreshed::New(tokens.access_token)
        }
        Err(auth::RefreshError::Rejected(message)) => {
            if expire {
                expire_login(slot);
            }
            note_refresh(slot, why, "rejected", Some(message));
            Refreshed::Rejected
        }
        Err(auth::RefreshError::Network(message)) => {
            note_refresh(slot, why, "network", Some(message));
            Refreshed::Network
        }
    }
}

/// 鍵を新しくしようとした記録（鍵そのものは入れない。うまくいかないときに、設定の画面でわけを出す）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefreshNote {
    /// 時（UNIX 秒）
    pub at: i64,
    /// なぜ新しくしたか: due（期限が近い）/ rejected（GitHub に断られた）/ manual（手で）
    pub why: String,
    /// ok / rejected（更新の鍵も使えない。ログインし直し）/ network（届かなかった）/ no_refresh（更新の鍵がない）/ no_record（ログインの記録がない）
    pub result: String,
    pub message: Option<String>,
}

fn note_refresh(slot: Slot, why: &str, result: &str, message: Option<String>) {
    let note = RefreshNote { at: now(), why: why.into(), result: result.into(), message: message.map(|m| without_tokens(&m)) };
    if let Ok(json) = serde_json::to_string(&note) {
        let _ = write(slot.note, &json);
    }
}

/// 最後に鍵を新しくしようとした記録
fn last_refresh_in(slot: Slot) -> Option<RefreshNote> {
    serde_json::from_str(&read(slot.note)?).ok()
}

/// 記録に残す文から、トークンらしいもの（ghu_… など）を外し、長ければ切る
fn without_tokens(text: &str) -> String {
    const PREFIXES: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    let mut out = String::new();
    let mut rest = text;
    'scan: while let Some(ch) = rest.chars().next() {
        for p in PREFIXES {
            if rest.starts_with(p) {
                let len = rest[p.len()..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(rest.len(), |i| p.len() + i);
                out.push_str("<鍵>");
                rest = &rest[len..];
                continue 'scan;
            }
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out.chars().take(300).collect()
}

/// ログインの鍵のようす（鍵そのものは入れない。設定の画面に出す）
#[derive(Debug, Clone, Serialize)]
pub struct LoginStatus {
    /// ログインの記録がある（「GitHub でログイン」の鍵。トークンを貼ったときは false）
    pub login: bool,
    /// 今の鍵が切れる時（UNIX 秒）
    pub expires_at: Option<i64>,
    /// 更新の鍵がある
    pub can_refresh: bool,
    /// 更新の鍵が切れる時
    pub refresh_expires_at: Option<i64>,
    /// この PC で使う期限
    pub valid_until: Option<i64>,
    /// 最後に新しくしようとした記録
    pub last_refresh: Option<RefreshNote>,
}

pub fn login_status() -> LoginStatus {
    login_status_in(Slot::APP)
}

/// login_status の、場所を選べる形
pub fn login_status_in(slot: Slot) -> LoginStatus {
    let record = login_record_in(slot);
    LoginStatus {
        login: record.is_some(),
        expires_at: record.as_ref().and_then(|r| r.expires_at),
        can_refresh: record.as_ref().is_some_and(|r| r.refresh_token.is_some()),
        refresh_expires_at: record.as_ref().and_then(|r| r.refresh_expires_at),
        valid_until: record.as_ref().and_then(|r| r.valid_until),
        last_refresh: last_refresh_in(slot),
    }
}

/// プロジェクトで使うトークン（専用 → いつもの。いつものがログインなら、期限が近ければ新しくする）
pub async fn fresh_token_for(owner: &str, repo: &str) -> Option<String> {
    if !owner.is_empty() && !repo.is_empty() {
        if let Some(t) = project_token(owner, repo) {
            return Some(t);
        }
    }
    fresh_default().await
}

/// 貼り付けたトークンを整える（前後の空白・改行を外す）。GitHub のトークンに使わない文字があれば、理由を返す
pub fn clean(token: &str) -> Result<String, String> {
    let t: String = token.trim().chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() {
        return Err("トークンを貼ってください".into());
    }
    if let Some(c) = t.chars().find(|c| !(c.is_ascii_alphanumeric() || *c == '_')) {
        return Err(format!(
            "トークンに使えない文字（{}）が入っています。GitHub の画面でコピーし直して、そのまま貼ってください",
            c
        ));
    }
    Ok(t)
}

/// トークンの種類（先頭の文字で分かる）
pub fn kind_of(token: &str) -> &'static str {
    if token.starts_with("gho_") {
        "oauth"
    } else if token.starts_with("github_pat_") {
        "fine-grained"
    } else if token.starts_with("ghp_") {
        "classic"
    } else if token.starts_with("ghu_") {
        "app"
    } else {
        "unknown"
    }
}

// --- アカウントの切り替え ---
// 今のアカウントは、今までどおりの場所（いつものトークン・ログインの記録・使うリポジトリの一覧・開いているリポジトリ）に置く。
// ほかのアカウントは、アカウントごとに「鍵」と「使うリポジトリ」に分けてしまっておき、切り替えるときに入れ替える
// （Windows の資格情報は 1 つにしまえる大きさに限りがあるので、まとめて 1 つにはしない）。
// 鍵は、今のアカウントの場所かしまってある場所の、どちらか 1 か所にだけ置く（更新の鍵は使うたびに変わるので、写しを残さない）

/// しまってあるアカウント（切り替えの一覧に出す。鍵そのものは入れない）
const ACCOUNTS_KEY: &str = "accounts";
const PROJECTS_KEY: &str = "projects";
const OWNER_KEY: &str = "github-owner";
const REPO_KEY: &str = "github-repo";

/// GitHub の名前は大文字・小文字を区別しないので、しまう場所の名前は小文字にそろえる
fn account_token_key(login: &str) -> String {
    format!("account-token-{}", login.to_lowercase())
}

fn account_projects_key(login: &str) -> String {
    format!("account-projects-{}", login.to_lowercase())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedAccount {
    pub login: String,
    pub avatar_url: Option<String>,
}

/// しまってある鍵（いつものトークンと、ログインの記録そのまま）
#[derive(Serialize, Deserialize)]
struct SavedKeys {
    token: String,
    login: Option<String>,
}

/// しまってある、使うリポジトリの一覧と、開いていたリポジトリ（ログアウトしても残す。もう一度ログインすれば続きから）
#[derive(Serialize, Deserialize, Default)]
struct SavedProjects {
    projects: Option<serde_json::Value>,
    owner: Option<String>,
    repo: Option<String>,
}

/// 切り替えの一覧（しまってあるアカウント）
pub fn saved_accounts() -> Vec<SavedAccount> {
    read(ACCOUNTS_KEY).and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
}

fn save_accounts(list: &[SavedAccount]) -> Result<(), String> {
    if list.is_empty() {
        delete(ACCOUNTS_KEY);
        return Ok(());
    }
    write(ACCOUNTS_KEY, &serde_json::to_string(list).map_err(|e| e.to_string())?)
}

fn drop_from_accounts(login: &str) -> Result<(), String> {
    let list: Vec<SavedAccount> = saved_accounts().into_iter().filter(|a| !a.login.eq_ignore_ascii_case(login)).collect();
    save_accounts(&list)
}

/// しまってあるアカウントの、使うリポジトリ（名前だけ。一覧の見出しに出す）
pub fn saved_projects_of(login: &str) -> Vec<(String, String)> {
    let saved: SavedProjects = read(&account_projects_key(login)).and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
    saved
        .projects
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|p| Some((p["owner"].as_str()?.to_string(), p["repo"].as_str()?.to_string())))
        .collect()
}

/// 一覧を、アカウントの分（GitHub のプロジェクト）と、この PC の分（ローカルのプロジェクト。アカウントといっしょにはしまわない。1.1）に分ける
fn split_local(projects: Option<serde_json::Value>) -> (Option<serde_json::Value>, Vec<serde_json::Value>) {
    let Some(serde_json::Value::Array(list)) = projects else { return (projects, Vec::new()) };
    let (local, github): (Vec<_>, Vec<_>) = list.into_iter().partition(|p| p["owner"].as_str().map(crate::local::is_local).unwrap_or(false));
    return (Some(serde_json::Value::Array(github)), local);
}

/// しまってあった一覧に、この PC の分（ローカルのプロジェクト）を足す。どちらもなければ None
fn with_local(saved: Option<serde_json::Value>, local: Vec<serde_json::Value>) -> Option<serde_json::Value> {
    if local.is_empty() {
        return saved;
    }
    let mut list = saved.and_then(|v| v.as_array().cloned()).unwrap_or_default();
    for p in local {
        if !list.iter().any(|q| q["owner"] == p["owner"] && q["repo"] == p["repo"]) {
            list.push(p);
        }
    }
    return Some(serde_json::Value::Array(list));
}

/// 一覧に GitHub のプロジェクトがあるか（ローカルのプロジェクトは、この PC のものなので数えない。7-20）
fn has_github_projects(projects: Option<serde_json::Value>) -> bool {
    split_local(projects).0.and_then(|v| v.as_array().map(|list| !list.is_empty())).unwrap_or(false)
}

/// 一覧の最初のプロジェクト（持ち主・名前）
fn first_project(projects: Option<serde_json::Value>) -> Option<(String, String)> {
    let first = projects?.as_array()?.first()?.clone();
    Some((first["owner"].as_str()?.to_string(), first["repo"].as_str()?.to_string()))
}

/// 一覧を戻したときに開くプロジェクト。しまったときに開いていたもの（ローカルのプロジェクトは、まだ一覧にあるときだけ）、
/// 分からなければ一覧の最初。決めないと、鍵と一覧があるのに何も開いていない空の画面になる（7-20・7-23）
fn project_to_open(owner: Option<String>, repo: Option<String>, projects: Option<serde_json::Value>) -> Option<(String, String)> {
    if let (Some(o), Some(r)) = (owner, repo) {
        let listed = projects
            .as_ref()
            .and_then(|v| v.as_array())
            .is_some_and(|list| list.iter().any(|p| p["owner"].as_str() == Some(&o) && p["repo"].as_str() == Some(&r)));
        if listed || !crate::local::is_local(&o) {
            return Some((o, r));
        }
    }
    first_project(projects)
}

/// 今の場所の、使うリポジトリの一覧と開いているリポジトリを、login の分としてしまい、今の場所は空にする。
/// ローカルのプロジェクトは、この PC のものなので、一覧に残す（開いていたのがローカルのプロジェクトなら、その持ち主と名前だけをしまう。戻したときに開く。7-23）
fn put_away_projects_of(login: &str) -> Result<(), String> {
    let (projects, local) = split_local(read(PROJECTS_KEY).and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok()));
    let saved = SavedProjects { projects, owner: read(OWNER_KEY), repo: read(REPO_KEY) };
    write(&account_projects_key(login), &serde_json::to_string(&saved).map_err(|e| e.to_string())?)?;
    match with_local(None, local) {
        Some(p) => write(PROJECTS_KEY, &p.to_string())?,
        None => delete(PROJECTS_KEY),
    }
    delete(OWNER_KEY);
    delete(REPO_KEY);
    Ok(())
}

/// login の分としてしまってある一覧を、今の場所に戻す（なければ空にする）。今の場所のローカルのプロジェクトは残す。開くプロジェクトも決める
fn bring_back_projects_of(login: &str) -> Result<(), String> {
    let key = account_projects_key(login);
    let saved: SavedProjects = read(&key).and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
    let (_, local) = split_local(read(PROJECTS_KEY).and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok()));
    let projects = with_local(saved.projects, local);
    match &projects {
        Some(p) => write(PROJECTS_KEY, &p.to_string())?,
        None => delete(PROJECTS_KEY),
    }
    match project_to_open(saved.owner, saved.repo, projects) {
        Some((o, r)) => {
            write(OWNER_KEY, &o)?;
            write(REPO_KEY, &r)?;
        }
        None => {
            delete(OWNER_KEY);
            delete(REPO_KEY);
        }
    }
    delete(&key);
    Ok(())
}

/// 今のアカウントをしまう（鍵・使うリポジトリの一覧・開いていたリポジトリ）。今の場所は空になる
pub fn stash_active(login: &str, avatar_url: Option<String>) -> Result<(), String> {
    let login = login.trim();
    if login.is_empty() {
        return Err("今のアカウントの名前が分かりません。少し待ってから、もう一度試してください".into());
    }
    if let Some(token) = default_token() {
        let keys = SavedKeys { token, login: read(LOGIN_KEY) };
        write(&account_token_key(login), &serde_json::to_string(&keys).map_err(|e| e.to_string())?)?;
        let mut list: Vec<SavedAccount> = saved_accounts().into_iter().filter(|a| !a.login.eq_ignore_ascii_case(login)).collect();
        list.insert(0, SavedAccount { login: login.to_string(), avatar_url });
        save_accounts(&list)?;
    }
    put_away_projects_of(login)?;
    delete(DEFAULT_KEY);
    delete(LOGIN_KEY);
    Ok(())
}

/// しまってあるアカウントか（鍵がある）
pub fn has_saved_keys(login: &str) -> bool {
    read(&account_token_key(login)).is_some()
}

/// しまってあるアカウントを、今のアカウントにする
pub fn restore(login: &str) -> Result<(), String> {
    let key = account_token_key(login);
    let keys: SavedKeys = read(&key)
        .and_then(|json| serde_json::from_str(&json).ok())
        .ok_or_else(|| format!("{} の鍵がこの PC にありません。もう一度ログインしてください", login))?;
    write(DEFAULT_KEY, &keys.token)?;
    match keys.login {
        Some(record) => write(LOGIN_KEY, &record)?,
        None => delete(LOGIN_KEY),
    }
    delete(&key);
    bring_back_projects_of(login)?;
    drop_from_accounts(login)
}

/// ログインしたばかりのアカウントが、前にこの PC で使っていたものなら、使うリポジトリの一覧を戻す（しまってあった古い鍵は捨てる）。
/// 戻したら true
pub fn adopt(login: &str) -> Result<bool, String> {
    delete(&account_token_key(login));
    drop_from_accounts(login)?;
    if read(&account_projects_key(login)).is_none() {
        return Ok(false);
    }
    // 今の場所に GitHub のプロジェクトがあれば（前の版で使っていた PC）、そちらを使う（しまってある一覧は消さずに残す）。
    // ローカルのプロジェクトは、ログアウトしても今の場所に残るので数えない（数えると、ローカルのプロジェクトがある PC では戻らない。7-20）
    if has_github_projects(read(PROJECTS_KEY).and_then(|json| serde_json::from_str(&json).ok())) {
        return Ok(false);
    }
    bring_back_projects_of(login)?;
    Ok(read(OWNER_KEY).is_some() && read(REPO_KEY).is_some())
}

/// しまってあるアカウントを、この PC から外す（鍵を消す。使うリポジトリの一覧は残すので、もう一度ログインすれば続きから）
pub fn forget(login: &str) -> Result<(), String> {
    delete(&account_token_key(login));
    drop_from_accounts(login)
}

/// ログアウトのとき: 使うリポジトリの一覧を、そのアカウントの分としてしまう（次にログインした別の人に、前の人の一覧を出さない）
pub fn put_away_projects(login: &str) -> Result<(), String> {
    if login.trim().is_empty() {
        return Ok(());
    }
    put_away_projects_of(login.trim())
}

/// 前のセットアップは、いつものトークンを最初のプロジェクト専用にも入れていた。
/// そのままだと、いつものトークンを入れ替えても専用（古いほう）が使われ続けるので、同じものは専用から外す
pub fn drop_duplicate_project_tokens(projects: &[(String, String)]) {
    let Some(default) = default_token() else { return };
    for (owner, repo) in projects {
        if project_token(owner, repo).as_deref() == Some(default.as_str()) {
            clear_project(owner, repo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-62（1.1 単体テスト仕様書）: アプリとコマンドで、鍵をしまう場所の名前が重ならない。アプリの名前は今のまま（#308）
    #[test]
    fn keeps_the_app_and_the_command_keys_apart() {
        let (app, cli) = (Slot::APP, Slot::CLI);
        assert_eq!((app.token, app.login, app.note), ("github-token", "github-login", "login-refresh-note"));
        for name in [app.token, app.login, app.note] {
            assert!(![cli.token, cli.login, cli.note].contains(&name), "{}", name);
        }
    }

    // ローカルのプロジェクトは、アカウントをしまう・戻すときに一覧に残る（4-2 #157）
    #[test]
    fn local_projects_stay_on_this_pc() {
        let all = serde_json::json!([
            { "owner": "y0zrin", "repo": "game", "name": "y0zrin/game" },
            { "owner": "_local", "repo": "game", "name": "game", "kind": "local", "path": "D:/works/game" },
        ]);
        let (github, local) = split_local(Some(all.clone()));
        assert_eq!(github, Some(serde_json::json!([all[0].clone()])));
        assert_eq!(local, vec![all[1].clone()]);
        assert_eq!(split_local(None), (None, Vec::new()));

        // 戻すとき: しまってあった分のうしろに、今の場所のローカルのプロジェクト（重なりは 1 つ）
        assert_eq!(with_local(github.clone(), local.clone()), Some(all.clone()));
        assert_eq!(with_local(Some(all.clone()), local.clone()), Some(all.clone()));
        assert_eq!(with_local(None, local.clone()), Some(serde_json::json!([all[1].clone()])));
        assert_eq!(with_local(github.clone(), Vec::new()), github);
        assert_eq!(with_local(None, Vec::new()), None);
    }

    // UT-110（1.1 単体テスト仕様書）: ログインし直したときに一覧を戻すかは、GitHub のプロジェクトだけで決める。開くのは一覧の最初（7-20）
    #[test]
    fn adopts_even_with_local_projects() {
        let github = serde_json::json!({ "owner": "y0zrin", "repo": "game", "name": "y0zrin/game" });
        let local = serde_json::json!({ "owner": "_local", "repo": "note", "name": "note", "kind": "local", "path": "D:/works/note" });
        // ローカルのプロジェクトだけなら、GitHub のプロジェクトはない（戻してよい）
        assert!(!has_github_projects(Some(serde_json::json!([local.clone()]))));
        assert!(!has_github_projects(Some(serde_json::json!([]))));
        assert!(!has_github_projects(None));
        // GitHub のプロジェクトが 1 つでもあれば、そちらを使う（戻さない）
        assert!(has_github_projects(Some(serde_json::json!([local.clone(), github.clone()]))));
        assert!(has_github_projects(Some(serde_json::json!([github.clone()]))));

        assert_eq!(first_project(Some(serde_json::json!([github.clone(), local.clone()]))), Some(("y0zrin".to_string(), "game".to_string())));
        assert_eq!(first_project(Some(serde_json::json!([local.clone()]))), Some(("_local".to_string(), "note".to_string())));
        assert_eq!(first_project(Some(serde_json::json!([]))), None);
        assert_eq!(first_project(None), None);
    }

    // UT-112（1.1 単体テスト仕様書）: アカウントの一覧を戻したときに開くプロジェクト（7-23）
    #[test]
    fn opens_a_project_after_bringing_back() {
        let game = serde_json::json!({ "owner": "y0zrin", "repo": "game" });
        let note = serde_json::json!({ "owner": "_local", "repo": "note", "kind": "local" });
        let all = Some(serde_json::json!([game.clone(), note.clone()]));
        let open = |o: &str, r: &str| Some((o.to_string(), r.to_string()));
        let at = |o: &str, r: &str| (Some(o.to_string()), Some(r.to_string()));
        // 開いていたものに戻る（GitHub も、ローカルも）
        let (o, r) = at("y0zrin", "game");
        assert_eq!(project_to_open(o, r, all.clone()), open("y0zrin", "game"));
        let (o, r) = at("_local", "note");
        assert_eq!(project_to_open(o, r, all.clone()), open("_local", "note"));
        // ローカルのプロジェクトが、しまっているあいだに一覧から外れていたら、一覧の最初
        let (o, r) = at("_local", "gone");
        assert_eq!(project_to_open(o, r, all.clone()), open("y0zrin", "game"));
        // 何を開いていたか分からなければ、一覧の最初
        assert_eq!(project_to_open(None, None, all.clone()), open("y0zrin", "game"));
        assert_eq!(project_to_open(None, None, Some(serde_json::json!([note]))), open("_local", "note"));
        // 一覧が空なら、開くものはない
        assert_eq!(project_to_open(None, None, None), None);
    }

    #[test]
    fn cleans_pasted_tokens() {
        assert_eq!(clean("  ghp_abc123\n").unwrap(), "ghp_abc123");
        assert_eq!(clean("github_pat_11AB CD").unwrap(), "github_pat_11ABCD");
        assert!(clean("").is_err());
        assert!(clean("ghp_ａｂｃ").unwrap_err().contains("使えない文字"));
        assert!(clean("ghp_abc-def").is_err());
    }

    #[test]
    fn knows_the_kind_of_token() {
        assert_eq!(kind_of("gho_x"), "oauth");
        assert_eq!(kind_of("github_pat_x"), "fine-grained");
        assert_eq!(kind_of("ghp_x"), "classic");
        assert_eq!(kind_of("ghu_x"), "app");
        assert_eq!(kind_of("xyz"), "unknown");
    }

    #[test]
    fn keeps_tokens_out_of_the_refresh_note() {
        assert_eq!(without_tokens("bad ghu_abc123XYZ and ghr_def_456."), "bad <鍵> and <鍵>.");
        assert_eq!(without_tokens("token=github_pat_11AB_cd&x"), "token=<鍵>&x");
        assert_eq!(without_tokens("通信できませんでした: timeout"), "通信できませんでした: timeout");
        assert_eq!(without_tokens(&"あ".repeat(400)).chars().count(), 300);
    }

    #[test]
    fn decides_when_to_refresh_the_login() {
        let t0 = 1_000_000;
        let tokens = auth::Tokens {
            access_token: "ghu_a".into(),
            expires_in: Some(28800),
            refresh_token: Some("ghr_b".into()),
            refresh_token_expires_in: Some(15_897_600),
        };
        let record = record_of(&tokens, t0, Some(t0 + 90 * 86400));
        // もらったばかり・8 時間の 10 分前まではそのまま
        assert_eq!(freshness(&record, t0), Freshness::Use);
        assert_eq!(freshness(&record, t0 + 28800 - 601), Freshness::Use);
        // 10 分前からは新しくする（切れたあとも、更新の鍵が生きていれば新しくできる）
        assert_eq!(freshness(&record, t0 + 28800 - 600), Freshness::Refresh);
        assert_eq!(freshness(&record, t0 + 86400), Freshness::Refresh);
        // この PC の期限（90 日）が過ぎたら、ログインし直し
        assert_eq!(freshness(&record, t0 + 90 * 86400), Freshness::Expired);
        // 更新の鍵も切れたら、ログインし直し
        let no_limit = LoginRecord { valid_until: None, ..record.clone() };
        assert_eq!(freshness(&no_limit, t0 + 15_897_600 + 1), Freshness::Expired);
        // 期限のない鍵は、この PC の期限だけを見る
        let forever = LoginRecord { expires_at: None, refresh_token: None, refresh_expires_at: None, valid_until: Some(t0 + 30 * 86400) };
        assert_eq!(freshness(&forever, t0 + 29 * 86400), Freshness::Use);
        assert_eq!(freshness(&forever, t0 + 30 * 86400), Freshness::Expired);
    }
}
