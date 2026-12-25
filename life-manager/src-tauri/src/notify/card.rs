//! Discord に送る 1 通の中身（#586）。操作 1 回の NoticeCard を受け取り、続けて行った操作をまとめて、Webhook に送る JSON にする。
//! ここは計算だけで、送るのは discord.rs。
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 操作 1 回の中身。画面が作り、送信待ち（outbox）にも残る。項目を足す時は、前に残したファイルも読めるように既定値を付ける
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NoticeCard {
    /// イベントの種類（issue_closed など）
    pub event: String,
    pub icon: String,
    /// タスクの題（番号は、送れた後の物を付ける）
    pub title: String,
    /// したこと。コメントなら、その中身
    pub text: String,
    /// 操作した人の名前（ニックネーム。なければユーザー名）。空なら Webhook の名前で送る
    pub who: String,
    pub login: String,
    pub avatar: String,
    /// リンク先（プルリク・リリースなど）。空なら、番号のタスクへのリンクを付ける
    pub url: String,
    /// チャンネルの全員を呼ぶ（@everyone）
    pub everyone: bool,
    /// @ で呼ぶ人の、Discord のユーザー ID（担当・返事・レビューの相手。#589）
    pub calls: Vec<String>,
}

/// 送る前の 1 枚。同じ人が同じタスクを続けて操作すると、lines が増える
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    who: String,
    login: String,
    avatar: String,
    /// 同じタスクかを見分ける鍵（「#12」）。番号がなければ空で、ほかの物とまとめない
    key: String,
    title: String,
    url: Option<String>,
    everyone: bool,
    calls: Vec<String>,
    lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    event: String,
    icon: String,
    text: String,
}

/// Discord の上限（docs.discord.com の Embed Limits・Execute Webhook）
const NAME_MAX: usize = 80;
const TITLE_MAX: usize = 256;
const TEXT_MAX: usize = 1500;
const CONTENT_MAX: usize = 2000;
const EMBEDS_MAX: usize = 10;
/// 1 通で呼ぶ人の数
const CALLS_MAX: usize = 40;
/// 1 通の中の、カードの文字の合計（上限は 6000）
const TOTAL_MAX: usize = 5500;
/// 同じ操作がこの数を超えたら、カードを並べずに 1 枚の一覧にする
const LIST_FROM: usize = 4;
pub const LIST_MAX: usize = 40;

/// 長い文を切って「…」
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    return text.chars().take(max - 1).collect::<String>() + "…";
}

/// Webhook の名前に使えるか。Discord は「discord」「clyde」の入った名前を断る（1 通が丸ごと届かなくなる）
fn usable_name(who: &str) -> Option<String> {
    let name = who.trim();
    let lower = name.to_lowercase();
    if name.is_empty() || lower.contains("discord") || lower.contains("clyde") {
        return None;
    }
    return Some(cut(name, NAME_MAX));
}

fn color(event: &str) -> u32 {
    return match event {
        "issue_closed" | "help_done" | "review_approved" => 0x3fb950,
        "issue_reopened" | "review_done" | "milestone_cleared" => 0xd29922,
        "help_asked" => 0xf85149,
        "pull_merged" => 0xa371f7,
        "status_changed" | "todo_toggled" | "issue_updated" => 0x8b949e,
        _ => 0x4c9aff,
    };
}

/// カードの印と色に使う操作を選ぶ順（大きい方）。Todo を付けてから完了にしたら「完了」を出す
fn weight(event: &str) -> u8 {
    return match event {
        "issue_updated" => 1,
        "todo_toggled" => 2,
        "status_changed" | "issue_promoted" => 3,
        "issue_created" | "routine_created" | "line_comment" => 4,
        "pull_merged" => 6,
        "milestone_cleared" => 7,
        _ => 5,
    };
}

impl Card {
    pub fn new(card: &NoticeCard, number: i64, url: Option<String>) -> Card {
        let key = if number == 0 { String::new() } else { crate::offline::issue_ref(number) };
        let title = if key.is_empty() { card.title.clone() } else { format!("{} {}", key, card.title) };
        return Card {
            who: card.who.clone(),
            login: card.login.clone(),
            avatar: card.avatar.clone(),
            key,
            title,
            url: if card.url.starts_with("https://") { Some(card.url.clone()) } else { url },
            everyone: card.everyone,
            calls: card.calls.iter().map(|id| crate::offline::config::clean_discord_id(id)).filter(|id| !id.is_empty()).collect(),
            lines: vec![Line { event: card.event.clone(), icon: card.icon.clone(), text: card.text.clone() }],
        };
    }

    /// 待たずに送り、ほかの操作とまとめない物（コメントと 🆘、全員を呼ぶ物、決まった時刻の通知）
    pub fn urgent(&self) -> bool {
        return self.everyone || self.lines.iter().any(|l| matches!(l.event.as_str(), "comment_added" | "help_asked" | "help_done" | "timed" | "reminder"));
    }

    pub fn by(&self, other: &Card) -> bool {
        return self.login == other.login && self.who == other.who;
    }

    /// 同じ人の、同じタスクの操作か
    pub fn same_task(&self, other: &Card) -> bool {
        return !self.key.is_empty() && self.key == other.key && self.by(other);
    }

    /// 後の操作を足す。「元に戻す」で取り消されて、送る物がなくなったら false
    pub fn add(&mut self, later: Card) -> bool {
        self.title = later.title;
        for line in later.lines {
            add_line(&mut self.lines, line, !later.calls.is_empty());
        }
        self.calls.extend(later.calls);
        return !self.lines.is_empty();
    }

    fn head(&self) -> &Line {
        return self.lines.iter().rev().max_by_key(|l| weight(&l.event)).expect("中身のないカードは送らない");
    }

    fn embed(&self, repo: &str) -> Value {
        let head = self.head();
        let text = self.lines.iter().map(|l| l.text.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        let mut embed = json!({
            "title": cut(&format!("{} {}", head.icon, self.title), TITLE_MAX),
            "description": cut(&text, TEXT_MAX),
            "color": color(&head.event),
            "footer": { "text": repo },
        });
        if let Some(url) = &self.url {
            embed["url"] = json!(url);
        }
        return embed;
    }

    fn size(&self) -> usize {
        return self.title.chars().count().min(TITLE_MAX) + self.lines.iter().map(|l| l.text.chars().count() + 1).sum::<usize>().min(TEXT_MAX) + 110;
    }
}

/// calls = この操作で、誰かを呼ぶ
fn add_line(lines: &mut Vec<Line>, line: Line, calls: bool) {
    let undoes: &[&str] = match line.event.as_str() {
        "issue_reopened" => &["issue_closed", "milestone_cleared"],
        "issue_closed" => &["issue_reopened"],
        _ => &[],
    };
    // 完了にしてすぐ元に戻した（その逆も）: どちらも送らない
    if let Some(i) = lines.iter().position(|l| undoes.contains(&l.event.as_str())) {
        lines.remove(i);
        return;
    }
    // 作った直後の編集は、作った物の一部として扱う（担当を付けて呼ぶ時は、なぜ呼んだかが分かるように残す）
    if !calls && line.event == "issue_updated" && lines.iter().any(|l| l.event == "issue_created") {
        return;
    }
    let same = lines.iter().position(|l| l.event == line.event);
    match (line.event.as_str(), same) {
        // 状態は、初めと最後だけを残す（未着手 → 進行中 → チェック待ち）。元の状態に戻ったら消す
        ("status_changed", Some(i)) => {
            let from = lines.remove(i).text;
            let from = from.split(ARROW).next().unwrap_or_default();
            let to = line.text.rsplit(ARROW).next().unwrap_or_default();
            if from != to {
                let text = format!("{}{}{}", from, ARROW, to);
                lines.push(Line { text, ..line });
            }
        }
        // Todo は、最後の数だけを残す
        ("todo_toggled", Some(i)) => {
            lines.remove(i);
            lines.push(line);
        }
        (_, Some(_)) if lines.iter().any(|l| l.event == line.event && l.text == line.text) => {}
        _ => lines.push(line),
    }
}

/// 状態の変更の、前と後の間に置く印（画面の lib/noticeText.ts と同じ）
const ARROW: &str = " → ";

/// 同じ人の操作を、1 通に何枚入れるか（1 枚は入れる）。初めの方が同じ操作なら、そこまでを一覧にする（LIST_MAX まで）
pub fn fit(cards: &[&Card]) -> usize {
    let same = cards.iter().take_while(|c| c.lines.len() == 1 && c.lines == cards[0].lines).count();
    if same >= LIST_FROM {
        return same.min(LIST_MAX);
    }
    let mut total = 0;
    let mut n = 0;
    for card in cards.iter().take(EMBEDS_MAX) {
        total += card.size();
        if n > 0 && total > TOTAL_MAX {
            break;
        }
        n += 1;
    }
    return n;
}

/// まとめて完了にした時のように、同じ操作が並んでいるか
fn listed(cards: &[&Card]) -> bool {
    return cards.len() >= LIST_FROM && cards.iter().all(|c| c.lines.len() == 1 && c.lines == cards[0].lines);
}

/// カードを Webhook に送る形にする。cards は同じ人の物で、fit() で数を決めておく
pub fn payload(cards: &[&Card], repo: &str) -> Value {
    let first = cards[0];
    let embeds = if listed(cards) {
        let line = &first.lines[0];
        let rows = cards.iter().map(|c| match &c.url {
            Some(url) => format!("[{}]({}) {}", c.key, url, cut(c.title.strip_prefix(&c.key).unwrap_or(&c.title).trim(), 60)),
            None => cut(&c.title, 60),
        });
        let text = rows.collect::<Vec<_>>().join("\n");
        vec![json!({
            "title": format!("{} {} 件のタスク", line.icon, cards.len()),
            "description": cut(&format!("{}\n{}", line.text, text), 4000),
            "color": color(&line.event),
            "footer": { "text": repo },
        })]
    } else {
        cards.iter().map(|c| c.embed(repo)).collect()
    };
    let everyone = cards.iter().any(|c| c.everyone);
    let mut calls: Vec<&str> = Vec::new();
    for id in cards.iter().flat_map(|c| &c.calls) {
        if calls.len() < CALLS_MAX && !calls.contains(&id.as_str()) {
            calls.push(id);
        }
    }
    let mut body = json!({ "embeds": embeds, "allowed_mentions": mentions(everyone, &calls) });
    // 埋め込みの中の @ では通知が届かないので、本文に書く
    let called: Vec<String> = everyone.then(|| "@everyone".to_string()).into_iter().chain(calls.iter().map(|id| format!("<@{}>", id))).collect();
    if !called.is_empty() {
        body["content"] = json!(called.join(" "));
    }
    if let Some(name) = usable_name(&first.who) {
        body["username"] = json!(name);
    }
    if first.avatar.starts_with("https://") {
        body["avatar_url"] = json!(first.avatar);
    }
    return body;
}

/// 呼んでよい相手。書いておかないと、コメントの中の @everyone でも全員が呼ばれる
fn mentions(everyone: bool, calls: &[&str]) -> Value {
    let mut allowed = if everyone { json!({ "parse": ["everyone"] }) } else { json!({ "parse": [] }) };
    if !calls.is_empty() {
        allowed["users"] = json!(calls);
    }
    return allowed;
}

/// テスト送信の文
pub const TEST_TEXT: &str = "Life Manager のテスト通知です。このチャンネルに通知が届きます。";

/// 文だけの 1 通（テスト送信・日報・決まった時刻の通知・前のバージョンで送信待ちに残った物）
pub fn text_payload(text: &str) -> Value {
    return json!({ "content": cut(text, CONTENT_MAX), "allowed_mentions": mentions(false, &[]) });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn card(login: &str, number: i64, event: &str, text: &str) -> Card {
        let notice = NoticeCard {
            event: event.into(),
            icon: "✅".into(),
            title: format!("題{}", number),
            text: text.into(),
            who: login.into(),
            login: login.into(),
            avatar: "https://avatars.githubusercontent.com/u/1".into(),
            ..NoticeCard::default()
        };
        return Card::new(&notice, number, Some(format!("https://github.com/o/r/issues/{}", number)));
    }

    fn texts(card: &Card) -> Vec<&str> {
        return card.lines.iter().map(|l| l.text.as_str()).collect();
    }

    #[test]
    fn todo_and_status_keep_the_last_state() {
        let mut c = card("ken", 12, "todo_toggled", "Todo 3 / 5");
        assert!(c.add(card("ken", 12, "todo_toggled", "Todo 4 / 5")));
        assert!(c.add(card("ken", 12, "status_changed", "未着手 → 進行中")));
        assert!(c.add(card("ken", 12, "status_changed", "進行中 → チェック待ち")));
        assert!(c.add(card("ken", 12, "issue_closed", "完了しました")));
        assert_eq!(texts(&c), ["Todo 4 / 5", "未着手 → チェック待ち", "完了しました"]);
        assert_eq!(c.head().event, "issue_closed");
        // 状態を元に戻したら、状態の行は消える
        let mut back = card("ken", 12, "status_changed", "未着手 → 進行中");
        assert!(!back.add(card("ken", 12, "status_changed", "進行中 → 未着手")));
    }

    #[test]
    fn undoing_a_close_sends_nothing() {
        let mut c = card("ken", 12, "issue_closed", "完了しました");
        assert!(!c.add(card("ken", 12, "issue_reopened", "もう一度開きました")));
        let mut with_todo = card("ken", 12, "todo_toggled", "Todo 5 / 5");
        with_todo.add(card("ken", 12, "issue_closed", "完了しました"));
        assert!(with_todo.add(card("ken", 12, "issue_reopened", "もう一度開きました")));
        assert_eq!(texts(&with_todo), ["Todo 5 / 5"]);
    }

    #[test]
    fn edits_right_after_creating_are_not_added() {
        let mut c = card("ken", 12, "issue_created", "作成しました");
        assert!(c.add(card("ken", 12, "issue_updated", "本文を変更しました")));
        assert_eq!(texts(&c), ["作成しました"]);
        let mut e = card("ken", 12, "issue_updated", "本文を変更しました");
        e.add(card("ken", 12, "issue_updated", "本文を変更しました"));
        e.add(card("ken", 12, "issue_updated", "担当: はな"));
        assert_eq!(texts(&e), ["本文を変更しました", "担当: はな"]);
    }

    #[test]
    fn only_the_same_person_and_task_are_merged() {
        assert!(card("ken", 12, "issue_closed", "").same_task(&card("ken", 12, "todo_toggled", "")));
        assert!(!card("ken", 12, "issue_closed", "").same_task(&card("hana", 12, "todo_toggled", "")));
        assert!(!card("ken", 12, "issue_closed", "").same_task(&card("ken", 13, "todo_toggled", "")));
        // 番号のない物どうしは、まとめない
        assert!(!card("ken", 0, "issue_closed", "").same_task(&card("ken", 0, "issue_closed", "")));
        assert!(card("ken", 12, "comment_added", "").urgent());
    }

    #[test]
    fn a_card_has_the_person_and_the_task() {
        let c = card("ken", 12, "issue_closed", "完了しました");
        let body = payload(&[&c], "action-game");
        assert_eq!(body["username"], "ken");
        assert_eq!(body["avatar_url"], "https://avatars.githubusercontent.com/u/1");
        assert_eq!(body["embeds"][0]["title"], "✅ #12 題12");
        assert_eq!(body["embeds"][0]["url"], "https://github.com/o/r/issues/12");
        assert_eq!(body["embeds"][0]["description"], "完了しました");
        assert_eq!(body["allowed_mentions"], json!({ "parse": [] }));
        assert!(body.get("content").is_none());
    }

    #[test]
    fn the_link_can_be_given() {
        let pull = NoticeCard { event: "pull_opened".into(), title: "背景".into(), url: "https://github.com/o/r/pull/21".into(), ..NoticeCard::default() };
        let c = Card::new(&pull, 21, Some("https://github.com/o/r/issues/21".into()));
        assert_eq!(payload(&[&c], "r")["embeds"][0]["url"], "https://github.com/o/r/pull/21");
    }

    #[test]
    fn only_the_named_people_are_called() {
        let (hana, ken) = ("223456789012345678", "323456789012345678");
        let call = |n: i64, event: &str, text: &str, ids: &[&str]| {
            let notice = NoticeCard { event: event.into(), title: "t".into(), text: text.into(), who: "sato".into(), calls: ids.iter().map(|s| s.to_string()).collect(), ..NoticeCard::default() };
            return Card::new(&notice, n, None);
        };
        let a = call(1, "issue_updated", "担当: はな", &[hana, "@everyone", "12"]);
        let b = call(2, "issue_updated", "担当: はな、けん", &[hana, ken]);
        let body = payload(&[&a, &b], "r");
        assert_eq!(body["content"], format!("<@{}> <@{}>", hana, ken));
        assert_eq!(body["allowed_mentions"], json!({ "parse": [], "users": [hana, ken] }));
        // 作った直後に担当を付けた: 呼ぶ時は、担当の行も残す
        let mut made = call(3, "issue_created", "作成しました", &[]);
        assert!(made.add(call(3, "issue_updated", "担当: はな", &[hana])));
        assert_eq!(texts(&made), ["作成しました", "担当: はな"]);
        assert_eq!(payload(&[&made], "r")["content"], format!("<@{}>", hana));
        // 全員と一緒に
        made.everyone = true;
        assert_eq!(payload(&[&made], "r")["allowed_mentions"], json!({ "parse": ["everyone"], "users": [hana] }));
        // 前のバージョンが残した通知（calls がない）も読める
        assert!(serde_json::from_str::<NoticeCard>(r#"{"event":"issue_closed"}"#).unwrap().calls.is_empty());
    }

    #[test]
    fn everyone_is_called_only_when_asked() {
        let mut c = card("ken", 12, "comment_added", "@everyone みて");
        assert_eq!(payload(&[&c], "r")["allowed_mentions"], json!({ "parse": [] }));
        c.everyone = true;
        let body = payload(&[&c], "r");
        assert_eq!(body["content"], "@everyone");
        assert_eq!(body["allowed_mentions"], json!({ "parse": ["everyone"] }));
        assert_eq!(text_payload("@everyone 日報")["allowed_mentions"], json!({ "parse": [] }));
    }

    #[test]
    fn names_discord_refuses_are_left_out() {
        for name in ["", "  ", "Discord好き", "clyde2"] {
            let mut c = card("ken", 1, "issue_closed", "");
            c.who = name.into();
            assert!(payload(&[&c], "r").get("username").is_none(), "{}", name);
        }
        let mut long = card("ken", 1, "issue_closed", "");
        long.who = "あ".repeat(100);
        assert_eq!(payload(&[&long], "r")["username"].as_str().unwrap().chars().count(), 80);
    }

    #[test]
    fn many_same_operations_become_a_list() {
        let cards: Vec<Card> = (1..=60).map(|n| card("ken", n, "issue_closed", "完了しました")).collect();
        let refs: Vec<&Card> = cards.iter().collect();
        assert_eq!(fit(&refs), LIST_MAX);
        let body = payload(&refs[..LIST_MAX], "r");
        assert_eq!(body["embeds"].as_array().unwrap().len(), 1);
        assert_eq!(body["embeds"][0]["title"], "✅ 40 件のタスク");
        assert!(body["embeds"][0]["description"].as_str().unwrap().starts_with("完了しました\n[#1](https://github.com/o/r/issues/1) 題1\n"));
        // 3 件までと、違う操作は、カードを並べる
        assert_eq!(payload(&refs[..3], "r")["embeds"].as_array().unwrap().len(), 3);
        let other = card("ken", 99, "issue_created", "作成しました");
        let mixed: Vec<&Card> = refs[..11].iter().copied().chain([&other]).collect();
        // まとめて完了にして、最後の 1 つが別の通知になっても、同じ操作は一覧にする
        assert_eq!(fit(&mixed), 11);
        let others: Vec<Card> = (1..=12).map(|n| card("ken", n, "status_changed", &format!("{} → 進行中", n))).collect();
        assert_eq!(fit(&others.iter().collect::<Vec<_>>()), EMBEDS_MAX);
    }

    #[test]
    fn undo_also_takes_back_the_milestone() {
        let mut c = card("ken", 12, "milestone_cleared", "完了しました");
        assert!(!c.add(card("ken", 12, "issue_reopened", "再開しました")));
    }

    #[test]
    fn long_cards_stay_under_the_limits() {
        let cards: Vec<Card> = (1..=8).map(|n| card("ken", n, if n % 2 == 0 { "issue_updated" } else { "issue_created" }, &"長".repeat(3000))).collect();
        let refs: Vec<&Card> = cards.iter().collect();
        let n = fit(&refs);
        assert!((1..8).contains(&n));
        let body = payload(&refs[..n], "r");
        let total: usize = body["embeds"].as_array().unwrap().iter().map(|e| ["title", "description"].iter().map(|k| e[*k].as_str().unwrap().chars().count()).sum::<usize>()).sum();
        assert!(total <= 6000, "{}", total);
        assert_eq!(text_payload(&"あ".repeat(3000))["content"].as_str().unwrap().chars().count(), CONTENT_MAX);
    }
}
