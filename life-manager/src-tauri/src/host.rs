//! アプリの処理が使う「外側」（画面への知らせ・OS の通知・写しの置き場）と、GitHub のクライアント。
//! アプリとコマンド（lifemanager。変更 23）で中身を差し替えて、処理の関数は同じものを呼ぶ。
//! AppHandle は AppOutside の中だけで持つ（直に持つと、テストとコマンドの実行ファイルが画面の部品まで読み込む）
use crate::github::client::GitHubClient;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;

pub trait Outside: Send + Sync {
    /// 画面に知らせる
    fn emit(&self, event: &str, payload: Value);
    /// OS の通知を出す
    fn notify_os(&self, title: &str, body: &str) -> Result<(), String>;
    /// アプリのデータフォルダ（写しと送信待ちの置き場）。None なら、写しをファイルに残さない
    fn data_dir(&self) -> Result<Option<PathBuf>, String>;
    /// アプリの画面から呼んだか（false はコマンド）
    fn is_app(&self) -> bool;
}

/// 処理の関数に渡す「外側」
#[derive(Clone)]
pub struct Host(Arc<dyn Outside>);

impl Host {
    pub fn app(handle: tauri::AppHandle) -> Host {
        return Host(Arc::new(AppOutside(handle)));
    }

    /// 画面なし（コマンド）。画面への知らせは on_event に渡し、写しもファイルに残さない。
    /// アプリと同じファイルを 2 つのプロセスで書くと、送信待ちが消えることがあるので、アプリの置き場には触らない
    pub fn headless(on_event: fn(&str, &Value)) -> Host {
        return Host(Arc::new(Headless(on_event)));
    }

    pub fn is_app(&self) -> bool {
        return self.0.is_app();
    }

    pub fn emit(&self, event: &str, payload: Value) {
        self.0.emit(event, payload);
    }

    pub fn notify_os(&self, title: &str, body: &str) -> Result<(), String> {
        return self.0.notify_os(title, body);
    }

    pub fn data_dir(&self) -> Result<Option<PathBuf>, String> {
        return self.0.data_dir();
    }
}

struct AppOutside(tauri::AppHandle);

impl Outside for AppOutside {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }

    fn notify_os(&self, title: &str, body: &str) -> Result<(), String> {
        use tauri_plugin_notification::NotificationExt;
        return self.0.notification().builder().title(title).body(body).show().map_err(|e| e.to_string());
    }

    fn data_dir(&self) -> Result<Option<PathBuf>, String> {
        return self.0.path().app_data_dir().map(Some).map_err(|e| e.to_string());
    }

    fn is_app(&self) -> bool {
        return true;
    }
}

struct Headless(fn(&str, &Value));

impl Outside for Headless {
    fn emit(&self, event: &str, payload: Value) {
        (self.0)(event, &payload);
    }

    fn notify_os(&self, _title: &str, _body: &str) -> Result<(), String> {
        return Ok(());
    }

    fn data_dir(&self) -> Result<Option<PathBuf>, String> {
        return Ok(None);
    }

    fn is_app(&self) -> bool {
        return false;
    }
}

/// 今のプロジェクトのトークンの GitHub クライアント（ログインしていなければ None）
#[derive(Clone, Default)]
pub struct Session(Arc<Mutex<Option<GitHubClient>>>);

impl Session {
    pub fn with(client: GitHubClient) -> Session {
        return Session(Arc::new(Mutex::new(Some(client))));
    }
}

impl std::ops::Deref for Session {
    type Target = Mutex<Option<GitHubClient>>;

    fn deref(&self) -> &Self::Target {
        return &self.0;
    }
}

// 画面からの呼び出しでは、引数の Host と Session をアプリから取り出す（画面が渡す引数ではない）

impl<'de> CommandArg<'de, tauri::Wry> for Host {
    fn from_command(command: CommandItem<'de, tauri::Wry>) -> Result<Self, InvokeError> {
        return Ok(Host::app(command.message.webview_ref().app_handle().clone()));
    }
}

impl<'de> CommandArg<'de, tauri::Wry> for Session {
    fn from_command(command: CommandItem<'de, tauri::Wry>) -> Result<Self, InvokeError> {
        return Ok(command.message.webview_ref().state::<Session>().inner().clone());
    }
}
