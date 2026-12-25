//! チームで共有する Discord の Webhook を、リポジトリに保存するファイル（#271）。ファイルの中の文は、画面の言語に関係なく日本語のまま
use super::discord;
use serde::{Deserialize, Serialize};

pub const PATH: &str = "config/discord.yaml";

/// チームで共有している Webhook。URL を記録に出さないよう、Debug は付けない
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub url: String,
    /// 登録した人（ログイン名）
    pub by: String,
}

pub fn parse(content: &str) -> Option<Shared> {
    let file: serde_yaml::Value = serde_yaml::from_str(content).ok()?;
    let url = discord::clean_webhook(file.get("webhook")?.as_str()?)?;
    let by = file.get("by").and_then(|b| b.as_str()).unwrap_or_default().to_string();
    return Some(Shared { url, by });
}

/// ファイルの中身と、コミットのメッセージ
pub fn file_of(shared: Option<&Shared>) -> (String, &'static str) {
    return match shared {
        Some(s) => (format!(
            "# Discord の Webhook（Life Manager がチームで共有する）\n# この URL を知っている人は、誰でもチャンネルに書き込める。リポジトリを公開にする前に、Discord でこの Webhook を削除する\nwebhook: \"{}\"\nby: \"{}\"\n",
            s.url, s.by
        ), "Discord の Webhook を登録"),
        None => ("# Discord の Webhook（Life Manager がチームで共有する）。今は登録していない\nwebhook: \"\"\n".to_string(), "Discord の Webhook の登録を解除"),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://discord.com/api/webhooks/123/abc-DEF_9";

    #[test]
    fn the_file_is_read_back() {
        let s = Shared { url: format!("{}?thread_id=77", URL), by: "sato-taro".to_string() };
        assert!(parse(&file_of(Some(&s)).0) == Some(s));
        assert!(parse(&file_of(None).0).is_none());
        // 人が書いた物・壊れた物・Discord ではない URL
        assert!(parse(&format!("webhook: {}\n", URL)).is_some_and(|s| s.url == URL && s.by.is_empty()));
        for bad in ["", "webhook: [", "webhook: https://example.com/api/webhooks/1/x\n", "webhook: 5\n", "- a\n"] {
            assert!(parse(bad).is_none());
        }
    }
}
