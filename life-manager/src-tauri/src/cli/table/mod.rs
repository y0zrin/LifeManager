//! コマンドの表。分野ごとのファイルに TABLE を置き、ここに並べる（並びは --help に出す順）
pub mod actions;
pub mod base;
pub mod config;
pub mod git;
pub mod issue;
pub mod journal;
pub mod plan;
pub mod project;
pub mod pull;
pub mod release;
pub mod team;
pub mod work;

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
    ("journal", "日誌と日報"),
    ("routine", "ルーチン（決まった日時にタスクを作る）"),
    ("reminder", "タスクのリマインダー"),
    ("notice", "決まった時刻の通知と、Discord の確認"),
    ("work", "タスクの作業（ブランチを作って始める・止める・引き継ぐ・片付ける）"),
    ("git", "この PC の git（コミット・プッシュ・ブランチ・競合など）"),
    ("pull", "プルリク"),
    ("actions", "Actions（自動で動くビルドやテスト）と、GitHub のセキュリティのアラート"),
    ("release", "リリース"),
    ("team", "チームの権限と招待"),
    ("activity", "リポジトリで起きたことと、自分がすること"),
    ("history", "GitHub のコミットの履歴"),
    ("skill", "Claude Code のスキル（インストーラーが置く、このコマンドの手順）"),
    ("config", "リポジトリの設定（ボード・保存した見方・見積もりの単位・イベント通知など）"),
];

/// 全部のコマンド
pub fn all() -> Vec<&'static Spec> {
    [base::TABLE, project::TABLE, issue::TABLE, plan::TABLE, journal::TABLE, work::TABLE, git::TABLE, pull::TABLE, actions::TABLE, release::TABLE, team::TABLE, config::TABLE].into_iter().flatten().collect()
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
    ("take_login_notice", "アプリの画面に 1 回だけ出すメッセージ"),
    ("load_token", "コマンドは、使うときに毎回鍵を読む"),
    ("load_repo_config", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("set_repo_config", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("switch_project", "アプリで開いているプロジェクト。コマンドは --repo で指定する"),
    ("offline_status", "送信待ちはアプリだけが持つ（コマンドは、つながらなければ失敗で終わる）"),
    ("sync_outbox", "送信待ちはアプリだけが持つ"),
    ("resolve_conflict", "送信待ちはアプリだけが持つ"),
    ("refresh_scheduler", "アプリの中の予定の読み直し。アプリは 1 分ごとに設定を読むので、コマンドで変えた設定も反映される"),
    ("send_notification", "アプリの画面から OS の通知を出す"),
    ("repo_root_files", "ワークフローのひな形を選ぶ画面で使う。コマンドでは、作業フォルダに YAML のファイルを直接書く"),
    ("media_read_local", "作業フォルダのファイルは、ターミナルからそのまま読める"),
    ("git_open_file", "この PC のアプリでファイルを開く"),
    ("git_open_terminal", "ターミナルを開く（コマンドは、もうターミナルで使っている）"),
    ("git_add_new_file", "ワークフローのひな形を置く画面で使う。コマンドでは、作業フォルダにファイルを直接書く"),
    ("git_gitignore_read", "作業フォルダの .gitignore は、ターミナルからそのまま読める"),
    ("git_gitignore_write", "作業フォルダの .gitignore は、そのまま書き換えられる（1 行足すときは git ignore）"),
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
    ("discord_connection", "Discord とつなぐのは、人がアプリで行う"),
    ("discord_connect", "Webhook の URL は鍵と同じなので、人がアプリで入れる"),
    ("discord_share", "Discord とつなぐのは、人がアプリで行う"),
    ("discord_disconnect", "Discord とつなぐのは、人がアプリで行う"),
    ("discord_copy_url", "Webhook の URL は鍵と同じなので、コマンドには出さない"),
    ("discord_delete_exposed", "Discord とつなぐのは、人がアプリで行う"),
    ("send_event_notice", "アプリで行ったプルリクやリリースの操作を Discord に通知する。コマンドの操作は通知しない"),
    ("discord_state", "送れなかった通知は、アプリだけが持つ"),
    ("discord_resend", "送れなかった通知は、アプリだけが持つ"),
];
