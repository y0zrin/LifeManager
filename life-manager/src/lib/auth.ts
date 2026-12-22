import { invoke } from "./invoke";
import { tr } from "./i18n";

// --- GitHub でログイン（デバイスフロー） ---

export interface DeviceCode {
  device_code: string;
  /** ブラウザで入れるコード（WDJB-MJHT など） */
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
}

export type Poll =
  | { status: "pending" }
  | { status: "slow_down"; interval: number }
  | { status: "done" }
  | { status: "expired" }
  | { status: "denied" }
  | { status: "failed"; message: string };

/** 「GitHub でログイン」に使う GitHub App の Client ID。空ならログインは使えない（トークンで入る） */
export const authClientId = () => invoke<string>("auth_client_id");
/** Life Manager App を入れる画面（GitHub。入れてあれば、リポジトリを足す画面に進める） */
export const authInstallUrl = () => invoke<string>("auth_install_url");
export const authStart = () => invoke<DeviceCode>("auth_start");
/** days: この PC で使う日数（過ぎたら、鍵を消してログインし直してもらう） */
export const authPoll = (deviceCode: string, days: number) => invoke<Poll>("auth_poll", { deviceCode, days });
/** ログアウト。login を渡すと、使うリポジトリの一覧をそのアカウントの分としてしまう（次に同じアカウントでログインすれば続きから） */
export const signOut = (login?: string) => invoke<string>("sign_out", { login: login || null });

// --- アカウントの切り替え（この PC でログインしたアカウントをしまっておき、入れ替える） ---

/** しまってあるアカウント（切り替えの一覧に出す） */
export interface SavedAccount {
  login: string;
  avatar_url: string | null;
  /** 使うリポジトリ（owner/repo） */
  projects: string[];
}

export const listAccounts = () => invoke<SavedAccount[]>("list_accounts");
/** 今のアカウントをしまう（別のアカウントを足すとき） */
export const stashAccount = (login: string, avatarUrl?: string | null) => invoke<void>("stash_account", { login, avatarUrl: avatarUrl ?? null });
/** しまってあるアカウントに切り替える（今のアカウントはしまう） */
export const switchAccount = (current: string, currentAvatar: string | null | undefined, target: string) =>
  invoke<void>("switch_account", { current, currentAvatar: currentAvatar ?? null, target });
/** しまってあるアカウントを、今のアカウントにする（今のアカウントがないとき） */
export const restoreAccount = (login: string) => invoke<void>("restore_account", { login });
/** ログインしたばかりのアカウントが、前にこの PC で使っていたものなら一覧を戻す（開くリポジトリまで戻ったら true） */
export const adoptLogin = (login: string) => invoke<boolean>("adopt_login", { login });
/** しまってあるアカウントを、この PC から外す */
export const forgetAccount = (login: string) => invoke<void>("forget_account", { login });
/** この PC で使う期限が来て、ログインの鍵を消したか（1 回だけ true） */
export const takeLoginNotice = () => invoke<boolean>("take_login_notice");

/** この PC で使う期限の選び方 */
export const LOGIN_PERIODS = [
  { days: 30, label: tr("30 日") },
  { days: 90, label: tr("90 日") },
  { days: 180, label: tr("半年") },
] as const;
const LOGIN_DAYS_STORE = "login-days";

/** 前に選んだ期限（なければ 90 日） */
export function loadLoginDays(): number {
  try {
    const v = Number(localStorage.getItem(LOGIN_DAYS_STORE));
    return LOGIN_PERIODS.some((p) => p.days === v) ? v : 90;
  } catch {
    return 90;
  }
}

export function storeLoginDays(days: number) {
  try {
    localStorage.setItem(LOGIN_DAYS_STORE, String(days));
  } catch {
    // 覚えられなくても、今回は選んだ期限で入る
  }
}

/** Life Manager App を入れてある先（自分のアカウント・組織） */
export interface Installation {
  id: number;
  account: { login: string; type: string; id: number };
  /** all: すべてのリポジトリ / selected: 選んだリポジトリだけ */
  repository_selection: "all" | "selected";
  /** 入れた先の設定の画面（リポジトリを足す・外す） */
  html_url: string;
}

export const listInstallations = async () => JSON.parse(await invoke<string>("list_installations")) as Installation[];

/**
 * Life Manager App を入れる画面を、このアカウントを選んだ状態で開く URL（GitHub の決まりの suggested_target_id）。
 * リポジトリを指定しないと、はじめは「すべてのリポジトリ」が選ばれている（その画面で「選んだものだけ」に変えられる）
 */
export const installUrlFor = (installUrl: string, targetId: number) =>
  targetId ? `${installUrl}/permissions?suggested_target_id=${targetId}` : installUrl;

/**
 * 「使用するリポジトリを選ぶ」（まだ入れていない）・「リポジトリを追加する」（もう入れてある）で開く画面。
 * 自分のアカウントに入れてあれば、その設定の画面（足して Save）。なければ、自分のアカウントを選んだ状態の Install の画面
 */
export function repoAccessUrl(installUrl: string, me: { login: string; id: number }, installations: Installation[]): string {
  const mine = installations.find((i) => i.account.login.toLowerCase() === me.login.toLowerCase());
  return mine?.html_url || installUrlFor(installUrl, me.id);
}

/** GitHub で許可したアプリの一覧（Life Manager の許可を取り消すとき） */
export const APP_AUTHORIZATIONS_PAGE = "https://github.com/settings/apps/authorizations";

/**
 * セットアップの途中（最初の画面を出してから、使うリポジトリを選ぶまで）。
 * このあいだに閉じたら、次に開いたときは前のプロジェクトを開かず、セットアップの続きから
 */
const SETUP_PENDING_STORE = "setup-pending";

export function markSetupPending(pending: boolean) {
  try {
    if (pending) localStorage.setItem(SETUP_PENDING_STORE, "1");
    else localStorage.removeItem(SETUP_PENDING_STORE);
  } catch {
    // 覚えられなくても、今のセットアップは続けられる
  }
}

export function isSetupPending(): boolean {
  try {
    return localStorage.getItem(SETUP_PENDING_STORE) === "1";
  } catch {
    return false;
  }
}

/** ログアウトしたことを、最初の画面に伝える（GitHub での許可の取り消し方を出すため） */
export const SIGNED_OUT_STORE = "signed-out";

// --- トークンの確認 ---

export interface RepoRef {
  owner: string;
  repo: string;
}

export interface RepoCheck extends RepoRef {
  ok: boolean;
  can_push: boolean;
  private: boolean;
  problem: "not_found" | "not_installed" | "no_issues" | "org_restricted" | "sso" | "error" | null;
  message: string | null;
}

export interface TokenReport {
  login: string;
  /** GitHub のアカウントの番号（Life Manager App を入れる画面を、このアカウントを選んだ状態で開くのに使う） */
  id: number;
  name: string | null;
  avatar_url: string;
  kind: "oauth" | "fine-grained" | "classic" | "app" | "unknown";
  /** "2026-12-27 00:00:00 +0900" の形。期限のないトークンは null。「GitHub でログイン」は、この PC で使う期限 */
  expires_at: string | null;
  scopes: string[] | null;
  repos: RepoCheck[];
}

/** token を渡せばそれを、渡さなければ owner/repo のプロジェクトで使うトークン（なければいつもの）を確かめる */
export const checkToken = (args: { token?: string; owner?: string; repo?: string; repos: RepoRef[] }) =>
  invoke<TokenReport>("check_token", { token: args.token ?? null, owner: args.owner ?? null, repo: args.repo ?? null, repos: args.repos });

export interface TokenOverview {
  has_default: boolean;
  default_kind: TokenReport["kind"] | null;
  projects: (RepoRef & { source: "project" | "default" | "none" })[];
}

export const tokenOverview = () => invoke<TokenOverview>("token_overview");

/**
 * 今のアカウント（GitHub の名前）。アカウントがなければ null。
 * ローカルのプロジェクトを開いているあいだ、画面の「自分」は使う人の名前（git の名前）で、アカウントの名前ではない。
 * その名前でしまうと戻せなくなるので、ログインの鍵を確かめて決める（7-21。つながらなければエラー）
 */
export async function currentAccount(isLocal: boolean, me: string): Promise<string | null> {
  if (!isLocal) return me;
  if (!(await tokenOverview()).has_default) return null;
  return (await checkToken({ repos: [] })).login;
}

/** 最後にログインの鍵を新しくしようとした記録（鍵そのものは来ない） */
export interface RefreshNote {
  /** UNIX 秒 */
  at: number;
  /** due: 期限が近い / rejected: GitHub に断られた（期限の前に使えなくなった） / manual: 設定の「今すぐ新しくしてみる」 */
  why: "due" | "rejected" | "manual";
  /** rejected: 更新の鍵も使えない / network: GitHub に届かなかった / no_refresh・no_record: 新しくするための記録がない */
  result: "ok" | "rejected" | "network" | "no_refresh" | "no_record";
  message: string | null;
}

/** ログインの鍵のようす（期限・前に新しくした結果） */
export interface LoginStatus {
  /** 「GitHub でログイン」の鍵（トークンを貼ったときは false） */
  login: boolean;
  /** 今の鍵が切れる時（UNIX 秒） */
  expires_at: number | null;
  can_refresh: boolean;
  refresh_expires_at: number | null;
  valid_until: number | null;
  last_refresh: RefreshNote | null;
}

export const loginStatus = () => invoke<LoginStatus>("login_status");
/** 今すぐ鍵を新しくしてみる（新しくできなくても、今の鍵は期限まで使える） */
export const refreshLoginNow = () => invoke<RefreshNote>("refresh_login_now");

const clock = (secs: number) => {
  const d = new Date(secs * 1000);
  return `${d.getMonth() + 1}/${d.getDate()} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
};

/** 設定 → トークン に出す、ログインの鍵のひとこと（ログインの鍵でなければ null） */
export function keyNoteOf(status: LoginStatus | null): { tone: "ok" | "warn"; text: string; detail?: string } | null {
  if (!status || (!status.login && !status.last_refresh)) return null;
  const last = status.last_refresh;
  if (last && last.result !== "ok") {
    const when = clock(last.at);
    const detail = last.message ?? undefined;
    // 手で試して新しくできなかったときは、今の鍵はそのまま使える
    if (last.why === "manual" && status.login && status.expires_at) {
      return { tone: "warn", text: tr("鍵を新しくできませんでした（{when}・{v}）。今の鍵は {clock} まで使えます", { when, v: last.message ?? last.result, clock: clock(status.expires_at) }), detail };
    }
    if (last.result === "network") return { tone: "warn", text: tr("鍵を新しくできませんでした（{when}・GitHub に届きませんでした）。つながったら、自動でもう一度試します", { when }), detail };
    if (last.result === "rejected") return { tone: "warn", text: tr("鍵を新しくできませんでした（{when}・期限が切れたか、GitHub で取り消されました）。もう一度ログインしてください", { when }), detail };
    return { tone: "warn", text: tr("鍵を新しくするための記録がありません（{when}）。もう一度ログインしてください", { when }), detail };
  }
  if (!status.login || !status.expires_at) return null;
  return {
    tone: "ok",
    text: tr("今の鍵は {clock} まで（その前に自動で新しくなります{v}）", { clock: clock(status.expires_at), v: last ? tr("・前に新しくした {clock}{v}", { clock: clock(last.at), v: last.why === "rejected" ? tr("（GitHub に断られたため）") : last.why === "manual" ? tr("（手で）") : "" }) : "" }),
  };
}
export const setDefaultToken = (token: string) => invoke<string>("set_token", { token });
export const setProjectToken = (owner: string, repo: string, token: string) => invoke<string>("set_project_token", { owner, repo, token });
export const clearProjectToken = (owner: string, repo: string) => invoke<string>("clear_project_token", { owner, repo });

export interface UserRepo {
  full_name: string;
  name: string;
  owner: { login: string; type: string; avatar_url: string };
  private: boolean;
  updated_at: string;
  permissions?: { admin?: boolean; push: boolean };
}

/** ログインした人が使えるリポジトリ（更新の新しい順） */
export const listUserRepos = async () => JSON.parse(await invoke<string>("list_user_repos")) as UserRepo[];

// --- 表示 ---

export const KIND_LABELS: Record<TokenReport["kind"], string> = {
  oauth: tr("GitHub でログイン（すべてのリポジトリ）"),
  "fine-grained": tr("Fine-grained トークン"),
  classic: tr("Classic トークン"),
  app: tr("GitHub でログイン（選んだリポジトリだけ）"),
  unknown: tr("トークン"),
};

/** 期限まで何日か（期限のないトークンは null） */
export function expiryOf(report: Pick<TokenReport, "expires_at">): { date: string; days: number } | null {
  if (!report.expires_at) return null;
  // "2026-12-27 00:00:00 +0900" → Date
  const m = report.expires_at.match(/^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2}):(\d{2}) ?([+-]\d{2})(\d{2})/);
  const at = m ? new Date(`${m[1]}-${m[2]}-${m[3]}T${m[4]}:${m[5]}:${m[6]}${m[7]}:${m[8]}`) : new Date(report.expires_at);
  if (Number.isNaN(at.getTime())) return null;
  const days = Math.floor((at.getTime() - Date.now()) / 86400000);
  return { date: `${at.getFullYear()}/${at.getMonth() + 1}/${at.getDate()}`, days };
}

/** 期限が近い（この日数以内）と、画面の上で知らせる */
export const EXPIRY_WARN_DAYS = 7;

/**
 * GitHub で Fine-grained トークンを作るページ（名前・期限・権限を入れた状態で開く）。
 * 使うリポジトリ（Repository access）だけは、GitHub の決まりで先に入れられないので、利用者が選ぶ
 */
export function tokenCreateUrl(owner?: string): string {
  const now = new Date();
  const stamp = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")} ${String(now.getHours()).padStart(2, "0")}${String(now.getMinutes()).padStart(2, "0")}`;
  const params = new URLSearchParams({
    name: `Life Manager ${stamp}`,
    description: tr("Life Manager で Issue・プルリク・Actions とファイル（設定・日誌）を読み書きする"),
    expires_in: "90",
    issues: "write",
    pull_requests: "write",
    contents: "write",
    actions: "write",
    statuses: "read",
    vulnerability_alerts: "read",
    security_events: "read",
    metadata: "read",
  });
  if (owner) params.set("target_name", owner);
  return `https://github.com/settings/personal-access-tokens/new?${params.toString()}`;
}

/** トークンの一覧の画面（Repository access を足すとき） */
export const TOKENS_PAGE = "https://github.com/settings/personal-access-tokens";
