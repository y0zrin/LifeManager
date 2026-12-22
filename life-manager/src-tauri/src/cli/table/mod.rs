//! コマンドの表。分野ごとのファイルに TABLE を置き、ここに並べる（並びは --help に出す順）
pub mod base;
pub mod issue;
pub mod plan;
pub mod project;

use super::spec::{Groups, Spec};

pub const GROUPS: Groups = &[
    ("guide", "AI がこのコマンドを使うときの手順"),
    ("commands", "全部のコマンドの一覧"),
    ("status", "ログインしているアカウントと、鍵の期限"),
    ("project", "プロジェクト（使うリポジトリ）"),
    ("issue", "タスク（task でも同じ）"),
    ("label", "ラベル"),
    ("milestone", "マイルストーン"),
    ("template", "タスクのテンプレート"),
];

/// 全部のコマンド
pub fn all() -> Vec<&'static Spec> {
    [base::TABLE, project::TABLE, issue::TABLE, plan::TABLE].into_iter().flatten().collect()
}

/// コマンドにしないアプリの処理と、そのわけ
#[cfg(test)]
pub const EXCLUDED: &[(&str, &str)] = &[
    ("get_app_version", "--version で出す"),
    ("open_manual", "アプリの画面を開く"),
    ("focus_main", "アプリの窓の操作"),
    ("notice_fit", "アプリの窓の操作"),
    ("set_tray_labels", "アプリの窓の操作"),
    ("set_close_to_tray", "アプリの窓の操作"),
    ("write_clipboard", "ターミナルからは、結果をそのまま使える"),
    ("media_open_local", "この PC のアプリでファイルを開く"),
    ("take_login_notice", "アプリの画面に 1 回だけ出す知らせ"),
    ("load_token", "コマンドは、使うときに毎回鍵を読む"),
    ("load_repo_config", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("set_repo_config", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("switch_project", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("offline_status", "送信待ちはアプリだけが持つ（コマンドは、つながらなければ失敗で終わる）"),
    ("sync_outbox", "送信待ちはアプリだけが持つ"),
    ("resolve_conflict", "送信待ちはアプリだけが持つ"),
    // ログインと鍵は、人がアプリで扱う（AI に鍵を渡さない）
    ("set_token", "鍵の入力は、人がアプリで行う"),
    ("set_project_token", "鍵の入力は、人がアプリで行う"),
    ("clear_project_token", "鍵の操作は、人がアプリで行う"),
    ("auth_client_id", "ログインは、人がアプリで行う"),
    ("auth_install_url", "ログインは、人がアプリで行う"),
    ("auth_start", "ログインは、人がアプリで行う"),
    ("auth_poll", "ログインは、人がアプリで行う"),
    ("sign_out", "ログインは、人がアプリで行う"),
    ("stash_account", "アカウントの切り替えは、人がアプリで行う"),
    ("switch_account", "アカウントの切り替えは、人がアプリで行う"),
    ("restore_account", "アカウントの切り替えは、人がアプリで行う"),
    ("adopt_login", "アカウントの切り替えは、人がアプリで行う"),
    ("forget_account", "アカウントの切り替えは、人がアプリで行う"),
    ("set_discord_webhook", "Webhook の URL は鍵と同じなので、人がアプリで入れる"),
    ("load_discord_webhook", "Webhook の URL は鍵と同じなので、コマンドには出さない"),
];
