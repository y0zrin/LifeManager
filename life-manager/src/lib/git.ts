// PC の git を呼び出す（スマホ版では使わない）。バックエンドの git::commands と対応する
import { invoke } from "./invoke";
import type { GitBranch, GitFolderCheck, GitHistory, GitOperation, GitRun, GitSetupStatus, GitStash, GitStatus, WatchFinding } from "./types";
import { rememberGitFailure } from "./gitFailure";
import { listSep, tr } from "./i18n";

// --- 準備 ---
export const gitVersion = () => invoke<string>("git_version");
export const setupStatus = () => invoke<GitSetupStatus>("git_setup_status");
/** Git をインストールする（数分かかる。途中で管理者の確認が出る） */
export const installGit = () => invoke<GitRun>("git_install");
export const setIdentity = (name: string, email: string) => invoke<GitRun>("git_set_identity", { name, email });
export const checkFolder = (path: string, owner: string, repo: string) =>
  invoke<GitFolderCheck>("git_check_folder", { path, owner, repo });
/** login（アプリのアカウント）を渡すと URL に入れて、この PC の git がそのアカウントで取りに行く（#245） */
export const cloneRepo = (parent: string, owner: string, repo: string, login?: string) =>
  invoke<{ run: GitRun; path: string }>("git_clone", { parent, owner, repo, login: login || null });

// --- 閲覧 ---
export const readStatus = (path: string) => invoke<GitStatus>("git_status", { path });
export const listBranches = (path: string) => invoke<GitBranch[]>("git_branches", { path });
export const listStashes = (path: string) => invoke<GitStash[]>("git_stashes", { path });
export const fileDiff = (path: string, file: string, staged: boolean, untracked: boolean) =>
  invoke<GitRun>("git_diff", { path, file, staged, untracked });
// --- プロジェクトを追加（URL からクローン・手元のフォルダを GitHub に上げる） ---
export interface CloneUrlResult {
  run: GitRun;
  path: string;
  /** GitHub のリポジトリなら、その持ち主と名前 */
  owner: string | null;
  repo: string | null;
}
export interface FolderState {
  /** このフォルダ自身がリポジトリ */
  is_repo: boolean;
  /** ほかのリポジトリの中にある（そのリポジトリのフォルダ） */
  inside: string | null;
  commits: number;
  files: number;
  has_gitignore: boolean;
  branch: string;
  origin: string | null;
}
/** .gitignore のひな形（Rust の git::publish と同じ名前） */
export type GitignoreTemplate = "visualstudio" | "unity" | "unreal" | "none";
export const cloneUrl = (parent: string, url: string, login?: string) =>
  invoke<CloneUrlResult>("git_clone_url", { parent, url, login: login || null });
export const folderState = (path: string) => invoke<FolderState>("git_folder_state", { path });
export const publishPrepare = (path: string, template: GitignoreTemplate, message: string) =>
  invoke<GitRun>("git_publish_prepare", { path, template, message });
export const remoteExists = (url: string) => invoke<boolean>("git_remote_exists", { url });
export const publishPush = (path: string, url: string, login?: string) =>
  invoke<GitRun>("git_publish_push", { path, url, login: login || null });
/** origin を、アプリのアカウントで GitHub に行く URL にする（#245） */
export const switchAccount = (path: string, login: string) => invoke<GitRun>("git_use_account", { path, login });

/** GitHub に断られたわけが、この PC の git のアカウントらしいとき（非公開で見えない・書く権限がない）、その行を返す */
export function accountProblemLine(message: string): string | null {
  const line = message.split(/\r?\n/).find((l) => /Repository not found|Permission to \S+ denied to|The requested URL returned error: 403/i.test(l));
  return line ? line.trim().replace(/\s+/g, " ") : null;
}

/** GitHub の URL（https・ssh）や「持ち主/名前」から、持ち主と名前を取り出す（Rust の parse_github と同じ決まり） */
export function parseGitHub(input: string): { owner: string; repo: string } | null {
  const s = input.trim();
  const at = s.toLowerCase().indexOf("github.com");
  let rest: string;
  if (at >= 0) rest = s.slice(at + "github.com".length);
  else if (!s.includes(":") && !s.includes("\\") && s.split("/").length === 2) rest = s;
  else return null;
  const parts = rest.replace(/^[:/]+/, "").split(/[/?#]/);
  const valid = (x: string | undefined): x is string => !!x && !x.startsWith("-") && /^[A-Za-z0-9._-]+$/.test(x);
  const owner = parts[0];
  const repo = parts[1]?.replace(/\.git$/, "");
  return valid(owner) && valid(repo) ? { owner, repo } : null;
}

/** 履歴（この PC の git から） */
export const readHistory = (path: string) => invoke<GitHistory>("git_history", { path });
/** 履歴（GitHub API から。スマホ版や、作業フォルダのない PC で使う。git の有無に関係なく使える） */
export const readGitHubHistory = (owner: string, repo: string) => invoke<GitHistory>("github_history", { owner, repo });

// --- 作業 ---
export const stage = (path: string, files: string[]) => invoke<GitRun>("git_stage", { path, files });
export const unstage = (path: string, files: string[]) => invoke<GitRun>("git_unstage", { path, files });
/** messages の 1 つ目が要約、2 つ目からは説明の段落 */
export const commit = (path: string, messages: string[], amend: boolean, allowEmpty: boolean) =>
  invoke<GitRun>("git_commit", { path, messages, amend, allowEmpty });
/** まだコミットがないときだけ、今のブランチに空の最初のコミットを作る（ステージしたものは入れない。6-5 #359） */
export const firstCommit = (path: string, message: string) => invoke<GitRun>("git_first_commit", { path, message });
/** まだ git でないフォルダを git にする（git init -b main。7-3 #415） */
export const initRepo = (path: string) => invoke<GitRun>("git_init", { path });
export const push = (path: string) => invoke<GitRun>("git_push", { path });
export const pull = (path: string) => invoke<GitRun>("git_pull", { path });
export const fetch = (path: string) => invoke<GitRun>("git_fetch", { path });
/** 見ているブランチだけを GitHub から読む（切り替えない） */
export const fetchBranch = (path: string, branch: string) => invoke<GitRun>("git_fetch_branch", { path, branch });
/** 見ているブランチを、切り替えずに GitHub の最新にする（今のブランチなら、ふつうのプル）。output は "created"（この PC に作った）・"local-ahead"（この PC の方が進んでいる） */
export const pullBranch = (path: string, branch: string) => invoke<GitRun>("git_pull_branch", { path, branch });
/** create なら作ってから切り替える（start があれば、そのコミットから作る） */
export const switchBranch = (path: string, branch: string, create: boolean, start: string | null = null) =>
  invoke<GitRun>("git_switch", { path, branch, create, start });
export const stashPush = (path: string, message: string) => invoke<GitRun>("git_stash_push", { path, message });
export const stashPop = (path: string, index: number) => invoke<GitRun>("git_stash_pop", { path, index });
export const stashDrop = (path: string, index: number) => invoke<GitRun>("git_stash_drop", { path, index });
export const tag = (path: string, name: string, target: string | null) =>
  invoke<GitRun>("git_tag", { path, name, target });
export const discardAll = (path: string, includeUntracked: boolean) =>
  invoke<GitRun>("git_discard_all", { path, includeUntracked });
export const openTerminal = (path: string) => invoke<void>("git_open_terminal", { path });

// --- 無視するファイル（.gitignore） ---
/** パターンに当てはまる、git で管理しているファイル（.gitignore に書いても無視されないもの） */
export const ignoreTracked = (path: string, pattern: string) => invoke<string[]>("git_ignore_tracked", { path, pattern });
/** 自分が since から作ったコミットの数（#238 今日のあなた） */
export const myCommitsSince = (path: string, since: string) => invoke<number>("git_my_commits_since", { path, since });
/** コミットの前の見張り（#234）: 変更のあるファイルの中の、大きすぎるファイルと、ツールが作るフォルダ */
export const commitWatch = (path: string, paths: string[]) => invoke<WatchFinding[]>("git_commit_watch", { path, paths });
/** .gitignore にパターンを 1 行書き足す。untrack があれば、先にそのパスのファイルを管理から外す（git rm --cached） */
export const ignoreAdd = (path: string, pattern: string, untrack: string | null, recursive: boolean) =>
  invoke<GitRun>("git_ignore_add", { path, pattern, untrack, recursive });
/** .gitignore の中身（改行は \n にそろえてある）。まだ無ければ exists: false */
export const readGitignore = (path: string) => invoke<{ text: string; exists: boolean }>("git_gitignore_read", { path });
export const writeGitignore = (path: string, text: string) => invoke<GitRun>("git_gitignore_write", { path, text });

/** 右クリックの「無視する」の選び方 */
export interface IgnoreRule {
  kind: "file" | "ext" | "folder";
  /** 画面に出す名前（ファイル名・.log・build/ など） */
  label: string;
  /** .gitignore に書く 1 行 */
  pattern: string;
  /** すでに管理しているファイルを外すときの、git rm のパスの指定（pattern と同じ範囲に当てはまる） */
  pathspec: string;
  /** git rm に -r が要る（フォルダ・拡張子） */
  recursive: boolean;
}

/** .gitignore で特別な意味を持つ文字（* ? [ \）と末尾の空白を、ただの文字として書く */
function escapeIgnore(name: string): string {
  return name.replace(/[\\*?[]/g, "\\$&").replace(/ +$/, (spaces) => spaces.replace(/ /g, "\\ "));
}

/**
 * そのファイルを無視するときの選び方: このファイルだけ・同じ拡張子のファイル・入っているフォルダ（すぐ上と、いちばん上）。
 * ファイルとフォルダは頭に / を付けて、その場所だけに当てはまるようにする（git rm --cached で外す範囲と同じになる）
 */
export function ignoreRules(path: string): IgnoreRule[] {
  const parts = path.split("/");
  const name = parts[parts.length - 1];
  const rules: IgnoreRule[] = [{ kind: "file", label: name, pattern: `/${escapeIgnore(path)}`, pathspec: path, recursive: false }];
  const dot = name.lastIndexOf(".");
  if (dot > 0 && dot < name.length - 1) {
    const ext = name.slice(dot + 1);
    rules.push({ kind: "ext", label: `.${ext}`, pattern: `*.${escapeIgnore(ext)}`, pathspec: `*.${ext}`, recursive: true });
  }
  const folders = new Set(parts.length > 1 ? [parts.slice(0, -1).join("/"), parts[0]] : []);
  for (const dir of folders) rules.push(folderIgnoreRule(dir));
  return rules;
}

/** そのフォルダ（その場所のものだけ）を無視する */
export function folderIgnoreRule(dir: string): IgnoreRule {
  return { kind: "folder", label: `${dir}/`, pattern: `/${escapeIgnore(dir)}/`, pathspec: `${dir}/`, recursive: true };
}

// --- コミットの操作 ---
export const detach = (path: string, hash: string) => invoke<GitRun>("git_detach", { path, hash });
/** コミットの内容（git show） */
export const showCommit = (path: string, hash: string) => invoke<GitRun>("git_show", { path, hash });
/** コミットの内容（GitHub API から。作業フォルダのないとき。形は git show と同じ） */
export const showGitHubCommit = (owner: string, repo: string, hash: string) =>
  invoke<GitRun>("github_commit_detail", { owner, repo, hash });
export const cherryPick = (path: string, hash: string) => invoke<GitRun>("git_cherry_pick", { path, hash });
export const revert = (path: string, hash: string) => invoke<GitRun>("git_revert", { path, hash });
export const reset = (path: string, hash: string, mode: "soft" | "mixed" | "hard") =>
  invoke<GitRun>("git_reset", { path, hash, mode });

// --- ブランチの操作 ---
export const merge = (path: string, branch: string) => invoke<GitRun>("git_merge", { path, branch });
export const rebase = (path: string, branch: string) => invoke<GitRun>("git_rebase", { path, branch });
export const pushBranch = (path: string, branch: string) => invoke<GitRun>("git_push_branch", { path, branch });
export const setUpstream = (path: string, branch: string) => invoke<GitRun>("git_set_upstream", { path, branch });
export const renameBranch = (path: string, from: string, to: string) =>
  invoke<GitRun>("git_rename_branch", { path, from, to });
export const deleteBranch = (path: string, branch: string, force: boolean) =>
  invoke<GitRun>("git_delete_branch", { path, branch, force });

// --- 競合を直す（マージツール） ---
export interface ConflictText {
  text: string;
  /** 文字でないファイル（画像など） */
  binary: boolean;
  /** 作業フォルダにない（片方で消されていた） */
  missing: boolean;
}
export const conflictFile = (path: string, file: string) => invoke<ConflictText>("git_conflict_file", { path, file });
/** 直した中身を書いて、ステージする */
export const resolveConflict = (path: string, file: string, text: string) => invoke<GitRun>("git_resolve_conflict", { path, file, text });
/** ファイルを片方の内容（ours・theirs）にするか、消したままにして（delete）、ステージする */
export const takeSide = (path: string, file: string, side: "ours" | "theirs" | "delete") => invoke<GitRun>("git_take_side", { path, file, side });
/** ファイルを、いつものアプリ（エディタなど）で開く */
export const openFile = (path: string, file: string) => invoke<void>("git_open_file", { path, file });
/** 作業フォルダに新しいファイルを置く（もうあれば書き換えない。ステージはしない） */
export const addNewFile = (path: string, file: string, text: string) => invoke<void>("git_add_new_file", { path, file, text });

/**
 * プッシュが、GitHub 側に新しいコミットがあって断られたとき、その行を返す（! [rejected] main -> main (fetch first) など）。
 * 先にプルで取り込めば送れる。ほかの断られ方（保護されたブランチ など）は null
 */
export function pushBehindLine(message: string): string | null {
  const line = message.split(/\r?\n/).find((l) => /\[rejected\].*\((fetch first|non-fast-forward)\)/.test(l));
  if (line) return line.trim().replace(/\s+/g, " ");
  return /non-fast-forward/.test(message) ? "" : null;
}

/**
 * プルが「この PC の変更が上書きされる」で止まったとき、止まったファイルを返す（4-47 #351）。
 * 「Your local changes to the following files would be overwritten by merge:」と
 * 「The following untracked working tree files would be overwritten by merge:」（merge のほかに checkout も）の下の、
 * 空白で始まる行がファイル。ほかの止まり方は null
 */
export function pullBlockedFiles(message: string): string[] | null {
  const files: string[] = [];
  let found = false;
  let inList = false;
  for (const line of message.split(/\r?\n/)) {
    if (/would be overwritten by (merge|checkout):\s*$/.test(line)) {
      found = true;
      inList = true;
    } else if (inList && /^\s+\S/.test(line)) {
      files.push(line.trim());
    } else {
      inList = false;
    }
  }
  return found ? files : null;
}

/** git のメッセージから、競合したファイルを読み取る（CONFLICT (content): Merge conflict in menu.txt など） */
export function conflictFilesIn(message: string): string[] {
  const files: string[] = [];
  for (const line of message.split(/\r?\n/)) {
    const m = /^CONFLICT \([^)]*\): (?:Merge conflict in )?(.+)$/.exec(line.trim());
    if (m) files.push(m[1].replace(/ deleted in .*$/, "").trim());
  }
  return files;
}

/** 戻してぶつかった退避の覚え（直し終えたら消す）。message は退避の文。
 *  date があるとき（「退避中」から手で戻したとき）は、文と日時が同じものを探す。ないときは、文が「: {message}」で終わるもの（6-15 #391） */
export interface PoppedStash {
  message: string;
  date?: string;
}

/**
 * マージの途中は、git が用意したマージの文（MERGE_MSG の 1 行目）を要約の欄に入れておく（6-14 #389）。
 * 入れた文は mergeFill に覚える。マージが終わった（中止した）とき、要約がその文のままなら消す。
 * 消したら、そのマージの間はもう入れない（6-26 #403）。変えることがなければ null
 */
export function applyMergeFill<T extends { summary: string; mergeFill?: string | null }>(draft: T, mergeMessage: string | null): T | null {
  const filled = draft.mergeFill ?? null;
  if (mergeMessage === filled) return null;
  if (!mergeMessage) return { ...draft, mergeFill: null, summary: draft.summary === filled ? "" : draft.summary };
  // 要約が空か、前のマージで入れた文のままなら、今のマージの文にする
  const keep = draft.summary.trim() !== "" && draft.summary !== filled;
  return { ...draft, mergeFill: mergeMessage, summary: keep ? draft.summary : mergeMessage };
}

/** 戻してぶつかった退避を、今の退避の一覧から探す（6-15 #391） */
export function findPoppedStash(stashes: GitStash[], popped: PoppedStash): GitStash | null {
  const date = popped.date;
  const found =
    date !== undefined
      ? stashes.find((s) => s.message === popped.message && s.date === date)
      : stashes.find((s) => s.message.endsWith(`: ${popped.message}`));
  return found ?? null;
}

/**
 * 退避を戻せなかったわけを、日本語の文にする（6-16 #393）。よく起きる 2 つだけ。ほかは null（git の文のまま出す）
 * - 「{file} already exists, no checkout」: 退避していた新しいファイルと同じ名前のファイルが、もうフォルダにある
 * - 「Your local changes to the following files would be overwritten by merge:」の下のファイル: 今の変更が、退避の中身で上書きされる
 *   （追加していないファイルの「untracked working tree files would be overwritten」は、プルでも出るので扱わない）
 */
export function stashPopFailure(message: string): string | null {
  const existing: string[] = [];
  for (const line of message.split(/\r?\n/)) {
    const m = /^(.+) already exists, no checkout$/.exec(line.trim());
    if (m) existing.push(m[1].trim());
  }
  if (existing.length > 0) {
    return tr("退避していた新しいファイル（{files}）と同じ名前のファイルが、もうフォルダにあるので戻せませんでした。そのファイルを消すか名前を変えてから、「退避中」から戻します", {
      files: existing.join(listSep()),
    });
  }
  const overwritten = /Your local changes to the following files would be overwritten/.test(message) ? pullBlockedFiles(message) : null;
  if (overwritten && overwritten.length > 0) {
    return tr("今の変更（{files}）が退避の中身で上書きされるので、戻せませんでした。先にコミットするか退避してから、「退避中」から戻します", {
      files: overwritten.join(listSep()),
    });
  }
  return null;
}

// --- 途中で止まった操作 ---
export const abortOperation = (path: string, operation: GitOperation) => invoke<GitRun>("git_abort", { path, operation });
export const continueOperation = (path: string, operation: GitOperation) =>
  invoke<GitRun>("git_continue", { path, operation });

// --- 画面に見せるコマンド ---

/**
 * 表示用のコマンド文字列（バックエンドの display_command と同じ書き方: 空白・"・* ? を含む引数だけ " で囲み、
 * 40 桁のコミットのハッシュは 7 桁で見せる）
 */
export function displayCommand(args: string[]): string {
  const parts = args.map((a) =>
    /^[0-9a-f]{40}$/i.test(a) ? a.slice(0, 7) : a === "" || /[\s"*?]/.test(a) ? `"${a.replace(/"/g, '\\"')}"` : a,
  );
  return ["git", ...parts].join(" ");
}

/** コミットの引数（バックエンドの git_commit と同じ順に並べる） */
export function commitArgs(messages: string[], amend: boolean, allowEmpty: boolean): string[] {
  const args = ["commit"];
  if (amend) args.push("--amend");
  if (allowEmpty) args.push("--allow-empty");
  for (const m of messages.map((s) => s.trim()).filter(Boolean)) args.push("-m", m);
  return args;
}

/**
 * バックエンドのエラーを「実行したコマンド」と「git のメッセージ」に分ける。
 * git の実行に失敗したときは 1 行目がコマンドになっている
 */
/** git のエラーが「git のリポジトリでない」か（作品のフォルダが、まだ git init していないとき。7-3 #415） */
export function isNotRepoError(message: string | null | undefined): boolean {
  return !!message && /not a git repository/i.test(message);
}

export function splitGitError(e: unknown): { command?: string; message: string } {
  // 画面の側で投げたエラー（Error）は、頭に「Error: 」を付けずに文だけ見せる
  const text = e instanceof Error ? e.message : String(e);
  const nl = text.indexOf("\n");
  if (text.startsWith("git ") && nl > 0) {
    const failure = { command: text.slice(0, nl), message: text.slice(nl + 1).trim() };
    // 「助けを求める」に添えるため、最後の失敗を覚えておく
    rememberGitFailure(failure.command, failure.message);
    return failure;
  }
  return { message: text };
}
