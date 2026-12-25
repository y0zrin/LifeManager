import { tr } from "./i18n";
export interface GitHubUser {
  login: string;
  avatar_url: string;
}

export interface GitHubLabel {
  name: string;
  color: string;
  description?: string;
}

export interface GitHubMilestone {
  number: number;
  title: string;
  description: string | null;
  due_on: string | null;
  state: string;
  open_issues: number;
  closed_issues: number;
  /** 作った日時（スプリントの開始日を決めていないときに使う） */
  created_at?: string;
  closed_at?: string | null;
}

export interface GitHubIssue {
  number: number;
  title: string;
  body: string | null;
  state: string;
  labels: GitHubLabel[];
  milestone: GitHubMilestone | null;
  assignees: GitHubUser[];
  comments: number;
  created_at: string;
  updated_at: string;
  /** 閉じた日時。開いている（開き直した）Issue は null */
  closed_at?: string | null;
  /** Issue の id（番号とは別。サブイシューをつなぐときに使う）。まだ送っていない Issue にはない */
  id?: number;
  /** 子の Issue の数と、そのうちクローズした数 */
  sub_issues_summary?: SubIssuesSummary;
  /** 親の Issue（API の URL。…/repos/持ち主/名前/issues/番号）。親がなければ null */
  parent_issue_url?: string | null;
  /** この Issue のリポジトリ（API の URL）。サブイシューの一覧では、ほかのリポジトリの Issue が混じることがある */
  repository_url?: string;
  html_url?: string;
  /** 閉じた理由（completed＝完了 / not_planned＝予定なし / duplicate＝重複）。開いていれば null か reopened */
  state_reason?: string | null;
  /** 作った人 */
  user?: { login: string; avatar_url: string };
  /** まだ GitHub に送っていない変更がある（オフラインのあいだの変更）。まだ作っていない Issue の番号は負の数（仮の番号） */
  _pending?: boolean;
  /** 送っているあいだ（GitHub から返事が来るまで。すぐ画面に出すための仮のもの） */
  _sending?: boolean;
  /** 送れなかった（わけ）。「もう一度」「やめる」を出す */
  _failed?: string;
}

/** 閉じ方（GitHub の「Close as …」と同じ） */
export type CloseReason = "completed" | "not_planned" | "duplicate";

/** GitHub に書いた結果。書けたら null、書けなかったらそのわけ（画面に出す文）。呼んだ側は、null のときだけ先へ進む（7-34） */
export type WriteFailure = string | null;

/** Issue の変更の履歴（GitHub のタイムライン）の 1 件。使う項目だけ */
/** 変更の履歴と、前に読んだものを出したときの読んだ時刻（つながっているときは null。時刻が分からない前の写しは ""。#274） */
export interface TimelineResult {
  events: TimelineEvent[];
  cachedAt: string | null;
}

export interface TimelineEvent {
  event: string;
  id?: number;
  actor?: { login: string } | null;
  created_at?: string;
  label?: { name: string; color: string };
  assignee?: { login: string };
  milestone?: { title: string };
  rename?: { from: string; to: string };
  commit_id?: string | null;
  state_reason?: string | null;
  /** cross-referenced: どこから触れられたか */
  source?: { type?: string; issue?: { number: number; title: string; html_url?: string; repository_url?: string; pull_request?: unknown } };
  /** sub_issue_added など */
  sub_issue?: { number: number; title: string };
  parent_issue?: { number: number; title: string };
}

export interface SubIssuesSummary {
  total: number;
  completed: number;
  percent_completed: number;
}

export interface GitHubComment {
  id: number;
  body: string;
  user: { login: string; avatar_url: string };
  created_at: string;
  updated_at: string;
  /** 書いた人とリポジトリの関わり（OWNER・MEMBER・COLLABORATOR・NONE など。GitHub が付ける） */
  author_association?: string;
  /** まだ GitHub に送っていないコメント */
  _pending?: boolean;
  /** 送っているあいだ（すぐ画面に出すための仮のもの） */
  _sending?: boolean;
  /** 送れなかった（わけ） */
  _failed?: string;
  /** 送れた（GitHub の返事のコメント）。読み直した一覧に入るまで、手元の置き場から出す */
  _sent?: boolean;
}

// --- オフラインのあいだの変更（送信待ち） ---

/** 送信待ちの 1 件 */
export interface PendingItem {
  /** Issue の操作・設定の保存・日誌・マイルストーン（#272） */
  kind: "issue" | "config" | "journal" | "milestone";
  /** Issue の番号（Issue の操作でなければ 0） */
  number: number;
  title: string;
  /** 何をするか（「作る」「閉じる」「ラベル・本文を変える」「コメントする」など） */
  action: string;
  at: string;
}

/** 行ごとの 3 方向のまとめの 1 かたまり（そのまま使える行 / 両方が別々に変えたところ） */
export type MergeHunk =
  | { kind: "same"; lines: string[] }
  | { kind: "conflict"; base: string[]; local: string[]; remote: string[] };

/** 送るときに GitHub 側の変更とぶつかった・送れなかったもの */
export interface SyncConflict {
  id: number;
  /** Issue の番号（設定・日誌なら 0） */
  number: number;
  title: string;
  field: "title" | "body" | "state" | "milestone" | "config" | "journal" | "comment" | "error";
  local: string;
  remote: string;
  /** 変える前の値 */
  base: string;
  message: string;
  /** config のときは設定の種類（routines など）、journal のときは日付 */
  kind: string;
  /** 本文・日誌のノート・コメントのときの、行ごとのまとめ */
  hunks: MergeHunk[] | null;
}

/** 片付け方: GitHub の内容を残す / 自分の変更で上書き / 直した内容を送る */
export type ConflictChoice = "remote" | "local" | "custom";

/** 操作が GitHub に送れたときに出す通知。message の「{issue}」は送れたあとの番号になる */
export interface EventNotice {
  message: string;
  channels: string[];
  /** Discord に送るカード（Rust の notify/card.rs の NoticeCard） */
  card: {
    /** 設定のイベントより細かい種類（印と色を決める。pull_merged など） */
    event: string;
    icon: string;
    title: string;
    text: string;
    who: string;
    login: string;
    avatar: string;
    /** リンク先（空なら、番号のタスク） */
    url: string;
    everyone: boolean;
    /** @ で呼ぶ人の、Discord のユーザー ID */
    calls: string[];
  };
}

/** 日誌を作る・ノートを保存したときの結果 */
export interface JournalResult {
  content: string;
  /** 送信待ちに並んだ（つながったら送る・作る） */
  pending: boolean;
}

export interface OfflineStatus {
  /** 最後の通信ができなかった */
  offline: boolean;
  pending: PendingItem[];
  conflicts: SyncConflict[];
}

export interface SyncResult {
  sent: number;
  pending: number;
  offline: boolean;
  /** 送るのを止めた理由（トークンが無効など） */
  stopped: string | null;
  /** 仮の番号 → GitHub の番号 */
  mapping: Record<string, number>;
}

export interface RoutineSchedule {
  frequency: string;
  days?: string[];
  day?: string | number;
  time: string;
  start_date?: string;
  end_date?: string;
}

export interface RoutineIssueTemplate {
  title: string;
  labels: string[];
  body?: string;
}

export interface Routine {
  name: string;
  schedule: RoutineSchedule;
  issue: RoutineIssueTemplate;
  auto_close?: string;
}

export interface NotificationSchedule {
  name: string;
  schedule: RoutineSchedule;
  type: string; // "today_tasks" | "overdue" | "summary" | "custom"
  message?: string;
  /** 送る先（"os" | "discord"）。空ならオフ */
  channels: string[];
  /** オフにしている間の、元の送り先 */
  paused?: string[];
}

export interface Reminder {
  issue_number: number;
  title: string;
  datetime: string; // "YYYY-MM-DDTHH:mm"
  channels: string[];
}

export interface EventEntry {
  enabled: boolean;
  channels: string[];
}

export interface EventNotificationConfig {
  enabled: boolean;
  os_for_own_actions: boolean;
  events: Record<string, EventEntry>;
}

export type EventType =
  | "issue_created"
  | "routine_created"
  | "issue_closed"
  | "issue_reopened"
  | "status_changed"
  | "comment_added"
  | "todo_toggled"
  | "issue_promoted"
  | "issue_updated"
  | "help_asked"
  | "help_done"
  /** プルリクの作成とマージ */
  | "pull"
  /** レビューの依頼と結果 */
  | "review"
  | "release"
  | "milestone_cleared";

export const EVENT_TYPE_LABELS: Record<EventType, string> = {
  issue_created: tr("タスクの作成"),
  routine_created: tr("ルーチンの作成"),
  issue_closed: tr("完了"),
  issue_reopened: tr("再開"),
  status_changed: tr("状態の変更"),
  comment_added: tr("コメント"),
  todo_toggled: tr("Todo のチェック"),
  issue_promoted: tr("メモをタスクに変更"),
  issue_updated: tr("タスクの編集"),
  help_asked: tr("🆘 助けて"),
  help_done: tr("🆘 解決"),
  pull: tr("プルリクの作成とマージ"),
  review: tr("レビューの依頼と結果"),
  release: tr("リリース"),
  milestone_cleared: tr("マイルストーンの達成"),
};

/** ボードのジャンル（タブ）: 未整理（整理して、やることを決める）・着手済み（やっていることを追う）・確認待ち（確かめて、終わらせる） */
export type BoardGenre = "triage" | "doing" | "review";

export interface BoardColumn {
  key: string;       // label name like "状態:進行中" or "none" for uncategorized
  title: string;     // display name like "進行中"
  emoji: string;     // emoji like "🔥"
  /** 置くボード（なければ、状態の名前から決める） */
  genre?: BoardGenre;
}

export interface BoardConfig {
  columns: BoardColumn[];
  /** 何枚のボード（タブ）のときに保存したか（1.0 から 3。ないのは 2 枚のとき〔確認待ちがなかった〕） */
  boards?: number;
}

export interface Project {
  owner: string;
  repo: string;
  name: string;
  /** 種類。ないのは github（1.0 までの形）。local は owner が `_local`、repo が名前（lib/project.ts） */
  kind?: "github" | "local";
  /** ローカルのプロジェクトの、作品のフォルダ */
  path?: string;
  /** GitHub へ移したローカルのプロジェクト（読むだけ）と、移した先（owner/repo。4-9 #163） */
  migrated?: boolean;
  migrated_to?: string;
}

// --- git（PC のみ。スマホ版では使わない） ---

/** git の実行結果。command は画面に見せる「実行したコマンド」 */
export interface GitRun {
  command: string;
  output: string;
}

/** 追加・削除した行数 */
/** コミットの前の見張りで見つけたもの（#234） */
export interface WatchFinding {
  /** large: GitHub が受け取らない大きなファイル / generated: ツールが作るフォルダ */
  kind: "large" | "generated";
  /** ファイル、またはフォルダ（最後の / なし） */
  path: string;
  /** generated: 作るツール（Unity など） */
  tool: string | null;
  /** large: 大きさ（バイト） */
  size: number | null;
  /** 当てはまった、変更のあるファイルの数 */
  files: number;
}

export interface GitLineStat {
  added: number;
  deleted: number;
}

/** 変更のあるファイル。staged / unstaged は git status の 1 文字（A/M/D/R/C/U/?）、変化がなければ空 */
export interface GitFileChange {
  path: string;
  orig_path: string | null;
  staged: string;
  unstaged: string;
  /** 行数。バイナリファイルなど数えられないときは null */
  staged_lines: GitLineStat | null;
  unstaged_lines: GitLineStat | null;
}

export interface GitStatus {
  /** 今のブランチ。ブランチから切り離されているときは空 */
  branch: string;
  /** 先頭のコミット（短縮）。まだコミットがなければ空 */
  head: string;
  last_subject: string;
  upstream: string | null;
  ahead: number;
  behind: number;
  /** まだどのリモートにもないコミットの数 */
  unpushed: number;
  /** GitHub の既定のブランチ（分かるときだけ） */
  default_branch: string | null;
  files: GitFileChange[];
  conflicted: boolean;
  /** 途中で止まっている操作（競合を直して続けるか、中止するのを待っている） */
  operation: GitOperation | null;
  /** マージで取り込んでいるのが上流のブランチのとき、その名前（origin/main など。git pull でぶつかったとき。6-9 #369） */
  merge_from?: string | null;
  /** マージの途中のとき、git が用意したコミットの文（MERGE_MSG）の 1 行目。要約の欄に初めから入れる（6-14 #389） */
  merge_message?: string | null;
}

export type GitOperation = "merge" | "rebase" | "cherry-pick" | "revert";

export interface GitBranch {
  name: string;
  current: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
  /** 上流のブランチが GitHub 側で消されている */
  gone: boolean;
  head: string;
  date: string;
  subject: string;
}

export interface GitStash {
  index: number;
  message: string;
  date: string;
  /** 退避したファイルの数（0 なら中身は空）。調べられなかったときは null */
  files: number | null;
}

/** 履歴のコミット 1 件 */
export interface GitCommit {
  hash: string;
  parents: string[];
  author: string;
  /** 作った日時（ISO 8601） */
  date: string;
  subject: string;
}

/** ブランチやタグが指しているコミット。remote は origin/… など、GitHub にあるブランチの控え */
export interface GitRefTip {
  kind: "branch" | "remote" | "tag";
  name: string;
  hash: string;
}

/** ブランチ画面・全体図の履歴（この PC の git か、GitHub API から作る） */
export interface GitHistory {
  /** 新しい順。子のコミットは必ず親より前 */
  commits: GitCommit[];
  refs: GitRefTip[];
  /** チェックアウト中のブランチ（この PC の git のときだけ） */
  head_branch: string | null;
  head: string | null;
  default_branch: string | null;
  truncated: boolean;
  source: "local" | "github";
}

/** 使う準備ができているか（Git が入っているか、コミットに使う名前とメールアドレスが決まっているか） */
export interface GitSetupStatus {
  /** Git のバージョン。入っていなければ null */
  git: string | null;
  user_name: string | null;
  user_email: string | null;
  /** この PC で使えるインストールの方法。自動では入れられないときは null */
  installer: "winget" | "download" | "xcode" | null;
}

export interface GitFolderCheck {
  is_repo: boolean;
  top_level: string;
  remote_url: string | null;
  /** origin がこのプロジェクトの GitHub リポジトリを指している */
  matches_project: boolean;
}

export type ViewType =
  /** スマホのメニュー（ホーム）。オーバービューもここにまとめる */
  | "menu"
  | "work"
  | "insights" | "dashboard" | "kanban" | "milestones" | "routines" | "timeline" | "gantt"
  | "branches" | "overview" | "pulls" | "actions" | "releases" | "activity"
  | "settings";
