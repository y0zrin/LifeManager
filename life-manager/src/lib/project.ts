// ローカルのプロジェクト（GitHub を使わない。1.1・L-01）の見分け方と、始めるときのコマンド
import { invoke } from "./invoke";
import { listSep, tr } from "./i18n";
import type { Project, ViewType } from "./types";

/** ローカルのプロジェクトの owner。GitHub のユーザー名には「_」が使えないので、GitHub のプロジェクトとぶつからない */
export const LOCAL_OWNER = "_local";

/** ローカルのプロジェクトか（owner か、プロジェクトの 1 件で見る） */
export function isLocalProject(project: string | { owner: string } | null | undefined): boolean {
  const owner = typeof project === "string" ? project : project?.owner;
  return owner === LOCAL_OWNER;
}

/** 画面に出すプロジェクトの名前。ローカルは名前だけ（owner の _local は出さない）、GitHub は owner/repo（7-5 #417） */
export function projectName(owner: string, repo: string): string {
  return isLocalProject(owner) ? repo : `${owner}/${repo}`;
}

/** ローカルのプロジェクトで出さない画面（GitHub にしかないもの。L-10・UT-50）。サイドバー・スマホのメニュー・画面の切り替えで外す */
const GITHUB_ONLY_VIEWS: readonly ViewType[] = ["activity", "pulls", "actions", "releases"];
const NO_VIEWS: readonly ViewType[] = [];

export function hiddenViews(isLocal: boolean): readonly ViewType[] {
  return isLocal ? GITHUB_ONLY_VIEWS : NO_VIEWS;
}

/** このプロジェクト（この PC だけ）の様子（local_info） */
export interface LocalInfo {
  /** 作品のフォルダ */
  root: string;
  /** データのフォルダ（作品のフォルダの .lifemanager） */
  data: string;
  /** データのフォルダを git で記録しているか（git がないと記録しない） */
  recording: boolean;
  /** 最後に記録した日時と題（まだなければ null） */
  last_at: string | null;
  last_title: string | null;
  /** 使う人（git の名前） */
  person: string;
}

export function localInfo(name: string): Promise<LocalInfo> {
  return invoke<LocalInfo>("local_info", { name });
}

/** GitHub へ移すものの数（4-9 #163） */
export interface MigratePlan {
  labels: number;
  milestones: number;
  tasks: number;
  comments: number;
  journals: number;
}

/** 移すものの数と、前に移しかけた先（local_migrate_plan） */
export interface MigrateInfo {
  plan: MigratePlan;
  /** 作品のフォルダ（GitHub に上げるフォルダ） */
  root: string;
  progress: { owner: string; repo: string; done: string[]; finished: boolean } | null;
}

/** 移す段（Rust の local::migrate::STEPS と同じ順）。migrate-progress の step */
export const MIGRATE_STEPS = ["labels", "milestones", "tasks", "numbers", "links", "files"] as const;
export type MigrateStep = (typeof MIGRATE_STEPS)[number];

/** 段ごとの進み（migrate-progress） */
export interface MigrateProgress {
  step: MigrateStep;
  done: number;
  total: number;
}

export async function migratePlan(name: string): Promise<MigrateInfo> {
  return JSON.parse(await invoke<string>("local_migrate_plan", { name }));
}

/** GitHub へ移す（続きからも）。終わると、GitHub のプロジェクトが一覧と作業フォルダに入る。kept は、移した先にもうあったので送らなかった設定のファイル */
export async function migrateToGitHub(name: string, owner: string, repo: string): Promise<{ owner: string; repo: string; tasks: number; kept: string[] }> {
  return JSON.parse(await invoke<string>("local_migrate", { name, owner, repo }));
}

/** 選んだフォルダの様子（local_probe） */
export interface LocalProbe {
  /** 作品のフォルダ（git のリポジトリの中を選んだら、いちばん上） */
  root: string;
  /** もう .lifemanager がある（続きから開く） */
  exists: boolean;
  /** .lifemanager の名前、なければフォルダの名前 */
  name: string;
  is_git: boolean;
  /** フォルダがまだない */
  missing: boolean;
}

export function probeLocal(path: string): Promise<LocalProbe> {
  return invoke<LocalProbe>("local_probe", { path });
}

/** 作る（gitInit なら先に git init -b main）。一覧に足し、開くプロジェクトにする */
export async function createLocal(path: string, name: string, gitInit: boolean): Promise<Project> {
  return JSON.parse(await invoke<string>("local_create", { path, name, gitInit }));
}

/** もう .lifemanager があるフォルダを開く。一覧に足し、開くプロジェクトにする */
export async function openLocal(path: string): Promise<Project> {
  return JSON.parse(await invoke<string>("local_open", { path }));
}

/** プロジェクトの名前に使えない字（Rust の local::projects と同じ。フォルダの名前にも使うので、Windows のファイル名に使えない字） */
const BAD_CHARS = /[\\/:*?"<>|]/;

/** プロジェクトの名前を確かめる。よければ null */
export function localNameError(name: string): string | null {
  if (name.trim() === "") return tr("プロジェクトの名前を入れてください");
  if (BAD_CHARS.test(name)) return tr("プロジェクトの名前に {chars} は使えません", { chars: '\\ / : * ? " < > |' });
  // Windows はフォルダの名前の終わりの「.」を消す（「..」は一つ上のフォルダになる）
  if (name.trim().endsWith(".")) return tr("プロジェクトの名前の終わりに「.」は使えません");
  return null;
}

/**
 * 自分の名前が before から now に変わったとき（プロジェクトを切り替えた・名前を読み終えた。GitHub のログイン名とローカルの名前は違う）の、
 * タスク一覧の担当者の絞り込み（"" はだれでも）。前の自分を指していたら、今の自分にする。ほかの人を選んでいたら、そのまま（6-3 #357）
 */
export function followMeFilter(filter: string, before: string | null, now: string | null): string {
  return filter === (before || "") ? now || "" : filter;
}

/** 作る欄の担当（初めは自分だけ）も同じ。前の自分だけのままなら、今の自分だけにする（6-3 #357） */
export function followMeAssignees(assignees: string[], before: string | null, now: string | null): string[] {
  const untouched = before ? assignees.length === 1 && assignees[0] === before : assignees.length === 0;
  return untouched ? (now ? [now] : []) : assignees;
}

/** 読めなかったファイルを broken/ へ移したときの知らせ（詳細設計 2.3・6-4 #358）。files はデータのフォルダからのパス（tasks/12/task.md など） */
export function brokenNotice(files: string[]): string {
  return tr("読めなかったファイルを broken に移しました: {files}", { files: files.join(listSep()) });
}
