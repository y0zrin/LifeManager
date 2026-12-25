//! Discord の Webhook に送る（#586）。
//! 操作の通知は少し待ってから送り、その間に続けて行った操作を 1 通にまとめる（中身は card.rs）。
//! Webhook の URL を知っている人は、誰でもそのチャンネルに書き込める。なので、URL はエラーの文にも記録にも出さない
use super::card::{self, Card, NoticeCard};
use super::share;
use crate::host::Host;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

// --- Webhook の URL ---

/// Discord の Webhook の URL か。そうなら、余分な所を除いた形を返す（スレッドの指定は残す）
pub fn clean_webhook(text: &str) -> Option<String> {
    let url = reqwest::Url::parse(text.trim()).ok()?;
    let host = url.host_str()?;
    if url.scheme() != "https" || !["discord.com", "ptb.discord.com", "canary.discord.com", "discordapp.com"].contains(&host) || url.port().is_some() {
        return None;
    }
    let mut parts = url.path_segments()?.filter(|p| !p.is_empty()).peekable();
    if parts.next()? != "api" {
        return None;
    }
    parts.next_if(|p| p.len() > 1 && p.starts_with('v') && p[1..].bytes().all(|b| b.is_ascii_digit()));
    if parts.next()? != "webhooks" {
        return None;
    }
    let id = parts.next().filter(|p| p.bytes().all(|b| b.is_ascii_digit()))?;
    let token = parts.next().filter(|p| p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))?;
    if parts.next().is_some() {
        return None;
    }
    let thread = url.query_pairs().find(|(k, v)| k == "thread_id" && v.bytes().all(|b| b.is_ascii_digit())).map(|(_, v)| format!("?thread_id={}", v));
    return Some(format!("https://{}/api/webhooks/{}/{}{}", host, id, token, thread.unwrap_or_default()));
}

/// プロジェクトの Webhook の URL（なければ None）。チームで共有している物があれば、それを使う
pub fn load_webhook_url_for_project(owner: &str, repo: &str) -> Option<String> {
    return share::choose(share::shared_copy(owner, repo), share::own_url(owner, repo));
}

pub const NOT_CONNECTED: &str = "Discord の Webhook URL が入っていません。設定 → 通知 の Discord で入れてください";

// --- 1 回送る ---

#[derive(Debug, Clone, PartialEq)]
pub enum SendError {
    /// Webhook の形ではない
    BadUrl,
    /// Webhook がない（Discord で削除された）。もう送らない
    Gone,
    /// 中身を断られた
    Rejected(u16),
    /// 送りすぎ。この時間だけ待つ
    Busy(Duration),
    Server(u16),
    Network,
}

impl SendError {
    /// 時間を置けば送れるかもしれない物
    fn retry(&self) -> bool {
        return matches!(self, SendError::Busy(_) | SendError::Server(_) | SendError::Network);
    }

    pub fn kind(&self) -> &'static str {
        return match self {
            SendError::BadUrl => "bad_url",
            SendError::Gone => "gone",
            SendError::Rejected(_) => "rejected",
            SendError::Busy(_) => "busy",
            SendError::Server(_) => "server",
            SendError::Network => "network",
        };
    }
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            SendError::BadUrl => "Discord の Webhook の URL ではありません".to_string(),
            SendError::Gone => "Webhook が見つかりません。Discord で削除された可能性があります。設定 → 通知 で新しい URL を入れてください".to_string(),
            SendError::Rejected(status) => format!("Discord が通知の内容を受け付けませんでした（HTTP {}）", status),
            SendError::Busy(_) => "Discord の送信回数の制限にかかりました。少し待ってから、もう一度送ってください".to_string(),
            SendError::Server(status) => format!("Discord 側でエラーが起きています（HTTP {}）。時間を置いて、もう一度送ってください", status),
            SendError::Network => "Discord につながりませんでした。ネットワークを確認してください".to_string(),
        };
        return f.write_str(&text);
    }
}

fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    return CLIENT.get_or_init(|| Client::builder().timeout(Duration::from_secs(15)).build().unwrap_or_default());
}

/// 1 回送って、Discord の返事を待つ（wait=true にしないと、保存できなかった時も成功が返る）
async fn post(url: &str, payload: &Value) -> Result<(), SendError> {
    let mut target = reqwest::Url::parse(url).map_err(|_| SendError::BadUrl)?;
    target.query_pairs_mut().append_pair("wait", "true");
    return ask(client().post(target).json(payload)).await.map(|_| ());
}

async fn ask(request: reqwest::RequestBuilder) -> Result<reqwest::Response, SendError> {
    let response = request.send().await.map_err(|e| {
        eprintln!("Discord につながりませんでした: {}", e.without_url());
        SendError::Network
    })?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let header = response.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<f64>().ok());
    let body: Value = response.json().await.unwrap_or_default();
    let error = match status.as_u16() {
        401 | 404 => SendError::Gone,
        429 => {
            let secs = header.or_else(|| body["retry_after"].as_f64()).filter(|s| s.is_finite()).unwrap_or(5.0);
            SendError::Busy(Duration::from_secs_f64(secs.clamp(0.0, 86_400.0) + 0.5))
        }
        s if s >= 500 => SendError::Server(s),
        s => SendError::Rejected(s),
    };
    eprintln!("Discord の返事: HTTP {} {}", status.as_u16(), body["message"].as_str().unwrap_or_default());
    return Err(error);
}

/// 送る。名前やアイコンが原因で断られた時に備えて、断られたら Webhook の名前でもう一度送る
async fn post_or_plain(url: &str, payload: &Value) -> Result<(), SendError> {
    let result = post(url, payload).await;
    if !matches!(result, Err(SendError::Rejected(_))) || payload.get("username").is_none() && payload.get("avatar_url").is_none() {
        return result;
    }
    let mut plain = payload.clone();
    if let Some(p) = plain.as_object_mut() {
        p.remove("username");
        p.remove("avatar_url");
    }
    return post(url, &plain).await;
}

/// Webhook の名前と、送り先のチャンネルのアドレス
pub struct WebhookPlace {
    pub name: String,
    pub link: Option<String>,
}

/// Discord に、Webhook の情報を聞く（チャンネルには何も届かない）。返事にはトークンが入っているので、いる物だけを取り出す
pub async fn look_up(url: &str) -> Result<WebhookPlace, SendError> {
    let response = ask(client().get(bare(url)?)).await?;
    let info: Value = response.json().await.map_err(|_| SendError::Network)?;
    return Ok(place_of(&info, url));
}

fn place_of(info: &Value, url: &str) -> WebhookPlace {
    let id = |v: &Value| v.as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).map(|s| s.to_string());
    // スレッドに送る URL なら、スレッドを開く
    let thread = url.split_once("thread_id=").map(|(_, t)| t.to_string());
    let link = id(&info["guild_id"]).zip(thread.or_else(|| id(&info["channel_id"]))).map(|(guild, channel)| format!("https://discord.com/channels/{}/{}", guild, channel));
    return WebhookPlace { name: info["name"].as_str().unwrap_or_default().to_string(), link };
}

/// Webhook を Discord から削除する。元に戻せない
pub async fn remove(url: &str) -> Result<(), SendError> {
    return ask(client().delete(bare(url)?)).await.map(|_| ());
}

/// スレッドの指定を除いた URL
fn bare(url: &str) -> Result<reqwest::Url, SendError> {
    let mut target = reqwest::Url::parse(url).map_err(|_| SendError::BadUrl)?;
    target.set_query(None);
    return Ok(target);
}

/// 今すぐ送って、届いたかを返す（テスト送信・日報。コマンドは送り終わる前に終わるので、順番待ちには入れない）
pub async fn send_now(url: &str, text: &str) -> Result<(), String> {
    let url = clean_webhook(url).ok_or_else(|| SendError::BadUrl.to_string())?;
    return try_now(&url, &card::text_payload(text), Duration::from_secs(20)).await.map_err(|e| e.to_string());
}

/// 送れなければ、limit の間だけやり直す
async fn try_now(url: &str, payload: &Value, limit: Duration) -> Result<(), SendError> {
    let until = Instant::now() + limit;
    loop {
        let Err(error) = post(url, payload).await else { return Ok(()) };
        let wait = if let SendError::Busy(wait) = error { wait } else { Duration::from_secs(2) };
        if !error.retry() || Instant::now() + wait >= until {
            return Err(error);
        }
        tokio::time::sleep(wait).await;
    }
}

// --- 順番待ち ---

/// 続けて行った操作を待つ時間と、待つ時間の上限。スマホは、ほかのアプリに移ると止められるので短くする
const HOLD: Duration = Duration::from_secs(if cfg!(target_os = "android") { 3 } else { 10 });
const HOLD_MAX: Duration = Duration::from_secs(if cfg!(target_os = "android") { 10 } else { 30 });
/// 送った後に空ける時間（Discord の上限は、2 秒で 5 回）
const GAP: Duration = Duration::from_millis(1000);
/// つながらない時にやり直す回数（待つ時間は 3 秒から倍にして、60 秒まで。全部で約 5 分）
const TRIES: u32 = 8;
/// 送れなかった通知を残しておく数
const UNSENT_MAX: usize = 50;

#[derive(Debug, Clone, PartialEq)]
enum Body {
    Text(String),
    Card(Card),
}

#[derive(Clone)]
struct Item {
    app: Host,
    owner: String,
    repo: String,
    url: String,
    body: Body,
    /// 並べた時刻と、送ってよくなる時刻
    since: Instant,
    ready: Instant,
    tries: u32,
}

impl Item {
    /// 待っている間に、同じ人のほかの操作とまとめてよいカード
    fn waiting(&self) -> Option<&Card> {
        return match &self.body {
            Body::Card(c) if self.tries == 0 && !c.urgent() => Some(c),
            _ => None,
        };
    }
}

/// 順番待ちに入れる。続けて行った操作はまとめ、同じ人が操作している間は送るのを待つ
fn put(items: &mut Vec<Item>, mut item: Item, now: Instant) {
    let Some(card) = item.waiting().cloned() else {
        // 待たない物。前に並んでいる物も先に送り、順番を変えない
        for earlier in items.iter_mut().filter(|i| i.url == item.url && i.tries == 0) {
            earlier.ready = now;
        }
        item.ready = now;
        items.push(item);
        return;
    };
    let same_place = |i: &Item| i.url == item.url && i.owner == item.owner && i.repo == item.repo;
    let found = items.iter().position(|i| same_place(i) && i.waiting().is_some_and(|c| c.same_task(&card)));
    if let Some(i) = found {
        let Body::Card(earlier) = &mut items[i].body else { return };
        if !earlier.add(card.clone()) {
            items.remove(i);
        }
    }
    for i in items.iter_mut().filter(|i| same_place(i) && i.waiting().is_some_and(|c| c.by(&card))) {
        i.ready = (now + HOLD).min(i.since + HOLD_MAX);
    }
    if found.is_none() {
        item.ready = now + HOLD;
        items.push(item);
    }
}

enum Next {
    /// 1 通で送る物
    Send(Vec<Item>),
    Wait(Instant),
    Idle,
}

/// 次に送る物を取り出す。同じ Webhook の中では、並んだ順に送る
fn take(items: &mut Vec<Item>, now: Instant) -> Next {
    let is_first = |k: usize| !items[..k].iter().any(|i| i.url == items[k].url);
    let Some(k) = (0..items.len()).find(|&k| items[k].ready <= now && is_first(k)) else {
        return (0..items.len()).filter(|&k| is_first(k)).map(|k| items[k].ready).min().map_or(Next::Idle, Next::Wait);
    };
    // 同じ人の操作が続けて並んでいれば、1 通に入れる
    let group: Vec<usize> = match &items[k].body {
        Body::Card(first) if !first.urgent() => {
            let same: Vec<usize> = (k..items.len()).filter(|&j| items[j].url == items[k].url).collect();
            let cards: Vec<&Card> = same
                .iter()
                .map_while(|&j| match &items[j].body {
                    Body::Card(c) if items[j].repo == items[k].repo && items[j].owner == items[k].owner && !c.urgent() && c.by(first) => Some(c),
                    _ => None,
                })
                .collect();
            same[..card::fit(&cards)].to_vec()
        }
        _ => vec![k],
    };
    let mut taken: Vec<Item> = group.iter().rev().map(|&j| items.remove(j)).collect();
    taken.reverse();
    return Next::Send(taken);
}

fn payload_of(batch: &[Item]) -> Value {
    let cards: Vec<&Card> = batch.iter().filter_map(|i| if let Body::Card(c) = &i.body { Some(c) } else { None }).collect();
    return match &batch[0].body {
        Body::Text(text) => card::text_payload(text),
        Body::Card(_) => card::payload(&cards, &batch[0].repo),
    };
}

// --- 結果 ---

/// プロジェクトごとの、送信の結果
#[derive(Default)]
struct Health {
    error: Option<SendError>,
    /// 送れなかった時刻（ISO）
    at: Option<String>,
    /// もう送らない URL（削除された物）
    dead: Option<String>,
    unsent: Vec<Item>,
}

struct Discord {
    items: Mutex<Vec<Item>>,
    health: Mutex<HashMap<String, Health>>,
    wake: Notify,
    sending: AtomicBool,
    started: OnceLock<()>,
}

fn discord() -> &'static Discord {
    static DISCORD: OnceLock<Discord> = OnceLock::new();
    return DISCORD.get_or_init(|| Discord { items: Mutex::default(), health: Mutex::default(), wake: Notify::new(), sending: AtomicBool::new(false), started: OnceLock::new() });
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    return m.lock().unwrap_or_else(|e| e.into_inner());
}

fn place(owner: &str, repo: &str) -> String {
    return format!("{}/{}", owner, repo).to_lowercase();
}

impl Discord {
    fn enqueue(&'static self, app: &Host, owner: &str, repo: &str, url: String, body: Body) {
        let now = Instant::now();
        let item = Item { app: app.clone(), owner: owner.into(), repo: repo.into(), url, body, since: now, ready: now, tries: 0 };
        if locked(&self.health).get(&place(owner, repo)).is_some_and(|h| h.dead.as_deref() == Some(item.url.as_str())) {
            self.keep_unsent(vec![item]);
            return;
        }
        put(&mut locked(&self.items), item, now);
        self.start();
        self.wake.notify_one();
    }

    fn start(&'static self) {
        self.started.get_or_init(|| {
            tauri::async_runtime::spawn(self.work());
        });
    }

    /// 送る係。アプリが動いている間、1 つだけ動く
    async fn work(&'static self) {
        loop {
            let next = {
                let mut items = locked(&self.items);
                let next = take(&mut items, Instant::now());
                self.sending.store(matches!(next, Next::Send(_)), Ordering::SeqCst);
                next
            };
            match next {
                Next::Send(batch) => {
                    let result = post_or_plain(&batch[0].url, &payload_of(&batch)).await;
                    self.settle(batch, result);
                    tokio::time::sleep(GAP).await;
                }
                Next::Wait(until) => {
                    let _ = tokio::time::timeout_at(until, self.wake.notified()).await;
                }
                Next::Idle => self.wake.notified().await,
            }
        }
    }

    fn settle(&self, mut batch: Vec<Item>, result: Result<(), SendError>) {
        let key = place(&batch[0].owner, &batch[0].repo);
        let Err(error) = result else {
            locked(&self.health).entry(key).or_default().error = None;
            return;
        };
        let tries = batch[0].tries + 1;
        if error.retry() && tries <= TRIES {
            let wait = match error {
                SendError::Busy(wait) => wait,
                _ => Duration::from_secs((3u64 << (tries - 1)).min(60)),
            };
            for item in &mut batch {
                item.tries = tries;
                item.ready = Instant::now() + wait;
            }
            locked(&self.items).splice(0..0, batch);
            return;
        }
        // 削除された Webhook には、もう送らない。並んでいる物も、送らずに残す
        if error == SendError::Gone {
            let url = batch[0].url.clone();
            let mut items = locked(&self.items);
            let (dead, live) = std::mem::take(&mut *items).into_iter().partition(|i| i.url == url);
            *items = live;
            batch.extend::<Vec<Item>>(dead);
        }
        let (app, owner, repo, url) = (batch[0].app.clone(), batch[0].owner.clone(), batch[0].repo.clone(), batch[0].url.clone());
        self.keep_unsent(batch);
        let unsent = {
            let mut health = locked(&self.health);
            let h = health.entry(key).or_default();
            h.dead = (error == SendError::Gone).then_some(url);
            h.error = Some(error.clone());
            h.at = Some(chrono::Utc::now().to_rfc3339());
            h.unsent.len()
        };
        app.emit("discord-failed", json!({ "owner": owner, "repo": repo, "kind": error.kind(), "message": error.to_string(), "unsent": unsent }));
    }

    fn keep_unsent(&self, batch: Vec<Item>) {
        let mut health = locked(&self.health);
        for item in batch {
            let unsent = &mut health.entry(place(&item.owner, &item.repo)).or_default().unsent;
            unsent.push(item);
            let over = unsent.len().saturating_sub(UNSENT_MAX);
            unsent.drain(..over);
        }
    }

    /// 並んでいる物をすぐに送り、終わるのを待つ（limit まで）
    async fn finish(&'static self, limit: Duration) {
        let until = Instant::now() + limit;
        for item in locked(&self.items).iter_mut().filter(|i| i.tries == 0) {
            item.ready = Instant::now();
        }
        self.wake.notify_one();
        while (!locked(&self.items).is_empty() || self.sending.load(Ordering::SeqCst)) && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

// --- 外から使う物 ---

/// 操作の通知を送る。Webhook を入れていないプロジェクトでは、何もしない
pub fn send_card(app: &Host, owner: &str, repo: &str, notice: &NoticeCard, number: i64, link: Option<String>) {
    let Some(url) = load_webhook_url_for_project(owner, repo) else { return };
    discord().enqueue(app, owner, repo, url, Body::Card(Card::new(notice, number, link)));
}

/// カードを今すぐ送って、届いたかを返す
pub async fn send_card_now(url: &str, notice: &NoticeCard, repo: &str) -> Result<(), String> {
    return try_now(url, &card::payload(&[&Card::new(notice, 0, None)], repo), Duration::from_secs(20)).await.map_err(|e| e.to_string());
}

/// 文だけの通知を送る（前のバージョンで送信待ちに残った物）
pub fn send_text(app: &Host, owner: &str, repo: &str, text: &str) {
    let Some(url) = load_webhook_url_for_project(owner, repo) else { return };
    discord().enqueue(app, owner, repo, url, Body::Text(text.to_string()));
}

/// アプリを終える前に、並んでいる通知を送る（待つのは 3 秒まで）
pub fn finish_before_exit() {
    if !locked(&discord().items).is_empty() || discord().sending.load(Ordering::SeqCst) {
        tauri::async_runtime::block_on(discord().finish(Duration::from_secs(3)));
    }
}

/// 送信の結果（設定の画面に出す）
pub fn state(owner: &str, repo: &str) -> Value {
    let health = locked(&discord().health);
    let h = health.get(&place(owner, repo));
    let error = h.and_then(|h| h.error.as_ref());
    let at = error.and(h.and_then(|h| h.at.as_ref()));
    return json!({ "kind": error.map(|e| e.kind()), "message": error.map(|e| e.to_string()), "at": at, "unsent": h.map_or(0, |h| h.unsent.len()) });
}

/// Webhook を入れ直した時・テスト送信が届いた時に、前の失敗を消す（送れなかった物は残す）
pub fn forget_error(owner: &str, repo: &str) {
    if let Some(h) = locked(&discord().health).get_mut(&place(owner, repo)) {
        h.error = None;
        h.dead = None;
    }
}

/// 送れなかった通知を、今の Webhook でもう一度送る。送る数を返す
pub fn resend(owner: &str, repo: &str) -> Result<usize, String> {
    let url = load_webhook_url_for_project(owner, repo).ok_or(NOT_CONNECTED)?;
    forget_error(owner, repo);
    let unsent = locked(&discord().health).get_mut(&place(owner, repo)).map(|h| std::mem::take(&mut h.unsent)).unwrap_or_default();
    let n = unsent.len();
    for item in unsent {
        discord().enqueue(&item.app, owner, repo, url.clone(), item.body);
    }
    // 押した人が待っているので、まとめるための時間は置かない
    let now = Instant::now();
    locked(&discord().items).iter_mut().filter(|i| i.url == url && i.tries == 0).for_each(|i| i.ready = now);
    discord().wake.notify_one();
    return Ok(n);
}

#[cfg(test)]
mod tests {
    use super::super::card::tests::card;
    use super::*;
    use std::io::{Read, Write};
    use std::sync::Arc;

    #[test]
    fn the_channel_can_be_opened() {
        let url = "https://discord.com/api/webhooks/123/abc";
        let info = json!({ "id": "123", "token": "abc", "name": "作品", "guild_id": "10", "channel_id": "20" });
        let place = place_of(&info, url);
        assert_eq!((place.name.as_str(), place.link.as_deref()), ("作品", Some("https://discord.com/channels/10/20")));
        assert_eq!(place_of(&info, &format!("{}?thread_id=30", url)).link.as_deref(), Some("https://discord.com/channels/10/30"));
        assert_eq!(place_of(&json!({ "name": "x", "guild_id": "../x", "channel_id": "20" }), url).link, None);
        assert_eq!(bare(&format!("{}?thread_id=30", url)).unwrap().as_str(), url);
    }

    #[test]
    fn only_discord_webhooks_are_accepted() {
        let ok = "https://discord.com/api/webhooks/123/ab-C_9";
        assert_eq!(clean_webhook(&format!("  {}\n", ok)).as_deref(), Some(ok));
        assert_eq!(clean_webhook("https://discord.com/api/v10/webhooks/123/ab-C_9/").as_deref(), Some(ok));
        assert_eq!(clean_webhook("https://discordapp.com/api/webhooks/1/a?thread_id=9&wait=true").as_deref(), Some("https://discordapp.com/api/webhooks/1/a?thread_id=9"));
        for bad in [
            "",
            "discord.com/api/webhooks/123/abc",
            "http://discord.com/api/webhooks/123/abc",
            "https://discord.com.example.com/api/webhooks/123/abc",
            "https://example.com/api/webhooks/123/abc",
            "https://discord.com:8443/api/webhooks/123/abc",
            "https://discord.com/api/webhooks/123",
            "https://discord.com/api/webhooks/abc/123",
            "https://discord.com/api/webhooks/123/abc/github",
            "https://discord.com/channels/123/456",
        ] {
            assert_eq!(clean_webhook(bad), None, "{}", bad);
        }
    }

    fn item(body: Body, now: Instant) -> Item {
        return Item { app: Host::headless(|_, _| {}), owner: "o".into(), repo: "r".into(), url: "u".into(), body, since: now, ready: now, tries: 0 };
    }

    fn add(items: &mut Vec<Item>, c: Card, now: Instant) {
        put(items, item(Body::Card(c), now), now);
    }

    fn sent(items: &mut Vec<Item>, now: Instant) -> usize {
        return match take(items, now) {
            Next::Send(batch) => batch.len(),
            _ => 0,
        };
    }

    #[test]
    fn operations_in_a_row_wait_and_go_together() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut items = vec![];
        add(&mut items, card("ken", 1, "todo_toggled", "Todo 1 / 2"), t);
        add(&mut items, card("ken", 1, "todo_toggled", "Todo 2 / 2"), t + s(1));
        add(&mut items, card("ken", 2, "issue_created", "作成しました"), t + s(2));
        assert_eq!(items.len(), 2);
        // 最後の操作から HOLD だけ待つ
        assert!(matches!(take(&mut items, t + HOLD + s(1)), Next::Wait(at) if at == t + s(2) + HOLD));
        assert_eq!(sent(&mut items, t + s(2) + HOLD), 2);
        assert!(items.is_empty());
    }

    #[test]
    fn waiting_has_a_limit() {
        let t = Instant::now();
        let mut items = vec![];
        for k in 0..100 {
            add(&mut items, card("ken", 1, "todo_toggled", &format!("Todo {} / 100", k)), t + Duration::from_secs(k));
            if k < HOLD_MAX.as_secs() {
                assert_eq!(items.len(), 1);
            }
        }
        assert_eq!(items[0].ready, t + HOLD_MAX);
    }

    #[test]
    fn undone_operations_are_not_sent() {
        let t = Instant::now();
        let mut items = vec![];
        add(&mut items, card("ken", 1, "issue_closed", "完了しました"), t);
        add(&mut items, card("ken", 1, "issue_reopened", "もう一度開きました"), t);
        assert!(matches!(take(&mut items, t + HOLD_MAX), Next::Idle));
    }

    #[test]
    fn comments_go_at_once_after_the_earlier_ones() {
        let t = Instant::now();
        let mut items = vec![];
        add(&mut items, card("ken", 1, "status_changed", "未着手 → 進行中"), t);
        add(&mut items, card("ken", 1, "comment_added", "始めます"), t);
        assert_eq!(items.len(), 2);
        assert_eq!(sent(&mut items, t), 1);
        assert_eq!(sent(&mut items, t), 1);
        // 先の物がやり直しを待っている間は、後の物を追い越させない
        put(&mut items, item(Body::Text("a".into()), t), t);
        items[0].tries = 1;
        items[0].ready = t + HOLD;
        put(&mut items, item(Body::Text("b".into()), t), t);
        assert!(matches!(take(&mut items, t), Next::Wait(at) if at == t + HOLD));
        // ほかの Webhook には送れる
        let other = Item { url: "v".into(), ..item(Body::Text("c".into()), t) };
        put(&mut items, other, t);
        assert!(matches!(take(&mut items, t), Next::Send(batch) if batch[0].url == "v"));
    }

    /// 決めた返事を順に返す、Discord の代わりのサーバー。受け取った要求（1 行目と本文）を返す
    fn stub(replies: Vec<(&'static str, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/webhooks/1/secret-token", server.local_addr().unwrap());
        let got = Arc::new(Mutex::new(vec![]));
        let log = got.clone();
        std::thread::spawn(move || {
            for (head, body) in replies {
                let (mut s, _) = server.accept().unwrap();
                let mut raw = vec![];
                let mut buf = [0u8; 4096];
                loop {
                    let n = s.read(&mut buf).unwrap();
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let Some((headers, rest)) = text.split_once("\r\n\r\n") else { continue };
                    let len: usize = headers.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                    if n == 0 || rest.len() >= len {
                        log.lock().unwrap().push(format!("{}\n{}", headers.lines().next().unwrap(), rest));
                        break;
                    }
                }
                write!(s, "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", head, body.len(), body).unwrap();
            }
        });
        return (url, got);
    }

    #[test]
    fn replies_are_told_apart() {
        tauri::async_runtime::block_on(async {
            let (url, got) = stub(vec![
                ("200 OK", "{}"),
                ("404 Not Found", r#"{"message":"Unknown Webhook","code":10015}"#),
                ("401 Unauthorized", "{}"),
                ("400 Bad Request", "{}"),
                ("429 Too Many Requests\r\nRetry-After: 2", "{}"),
                ("429 Too Many Requests", r#"{"retry_after":1.5}"#),
                ("502 Bad Gateway", "だめ"),
            ]);
            let text = card::text_payload("やあ");
            assert_eq!(post(&url, &text).await, Ok(()));
            assert_eq!(post(&url, &text).await, Err(SendError::Gone));
            assert_eq!(post(&url, &text).await, Err(SendError::Gone));
            assert_eq!(post(&url, &text).await, Err(SendError::Rejected(400)));
            assert_eq!(post(&url, &text).await, Err(SendError::Busy(Duration::from_millis(2500))));
            assert_eq!(post(&url, &text).await, Err(SendError::Busy(Duration::from_millis(2000))));
            assert_eq!(post(&url, &text).await, Err(SendError::Server(502)));
            assert!(got.lock().unwrap()[0].starts_with("POST /api/webhooks/1/secret-token?wait=true "));
            // もう誰も受けていない
            let error = post(&url, &text).await.unwrap_err();
            assert_eq!(error, SendError::Network);
            assert!(!error.to_string().contains("secret-token"));
        });
    }

    #[test]
    fn a_refused_name_is_sent_without_it() {
        tauri::async_runtime::block_on(async {
            let (url, got) = stub(vec![("400 Bad Request", "{}"), ("200 OK", "{}"), ("400 Bad Request", "{}")]);
            let c = card("ken", 1, "issue_closed", "完了しました");
            assert_eq!(post_or_plain(&url, &card::payload(&[&c], "r")).await, Ok(()));
            let got: Vec<String> = got.lock().unwrap().clone();
            assert!(got[0].contains("username") && !got[1].contains("username") && !got[1].contains("avatar_url"));
            // 名前を付けていない物は、やり直さない
            assert_eq!(post_or_plain(&url, &card::text_payload("a")).await, Err(SendError::Rejected(400)));
        });
    }

    #[test]
    fn sending_now_waits_for_the_limit_and_reports() {
        tauri::async_runtime::block_on(async {
            let (url, _) = stub(vec![("429 Too Many Requests\r\nRetry-After: 0.1", "{}"), ("200 OK", "{}"), ("429 Too Many Requests\r\nRetry-After: 60", "{}")]);
            assert_eq!(try_now(&url, &card::text_payload("a"), Duration::from_secs(5)).await, Ok(()));
            assert!(matches!(try_now(&url, &card::text_payload("a"), Duration::from_secs(5)).await, Err(SendError::Busy(_))));
            assert_eq!(send_now("https://example.com/", "a").await, Err("Discord の Webhook の URL ではありません".to_string()));
        });
    }

    // 送る係を通して: まとめて届く → 削除された Webhook には送るのをやめて、送れなかった物を残す
    #[test]
    fn the_queue_sends_and_stops_at_a_deleted_webhook() {
        static FAILED: Mutex<Vec<String>> = Mutex::new(vec![]);
        let app = Host::headless(|event, payload| locked(&FAILED).push(format!("{} {}", event, payload)));
        let (url, got) = stub(vec![("200 OK", "{}"), ("404 Not Found", "{}")]);
        let d: &'static Discord = Box::leak(Box::new(Discord { items: Mutex::default(), health: Mutex::default(), wake: Notify::new(), sending: AtomicBool::new(false), started: OnceLock::new() }));
        let send = |c: Card| d.enqueue(&app, "o", "r", url.clone(), Body::Card(c));
        send(card("ken", 1, "todo_toggled", "Todo 2 / 2"));
        send(card("ken", 1, "issue_closed", "完了しました"));
        tauri::async_runtime::block_on(d.finish(Duration::from_secs(5)));
        assert_eq!(got.lock().unwrap().len(), 1);
        assert!(got.lock().unwrap()[0].contains("Todo 2 / 2\\n完了しました"));
        assert!(locked(&d.health)["o/r"].error.is_none());
        send(card("ken", 2, "comment_added", "これ"));
        send(card("ken", 3, "comment_added", "あれ"));
        tauri::async_runtime::block_on(d.finish(Duration::from_secs(5)));
        send(card("ken", 4, "comment_added", "それ"));
        assert_eq!(got.lock().unwrap().len(), 2);
        assert_eq!(locked(&d.health)["o/r"].unsent.len(), 3);
        assert_eq!(locked(&d.health)["o/r"].error, Some(SendError::Gone));
        let failed = locked(&FAILED).clone();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].contains("\"kind\":\"gone\"") && !failed[0].contains("secret-token"));
    }
}
