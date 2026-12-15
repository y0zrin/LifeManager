// ローカルのプロジェクト（GitHub を使わない。1.1・L-01）の見分け方と、始めるときのコマンド
import { invoke } from "./invoke";
import { tr } from "./i18n";
import type { Project } from "./types";

/** ローカルのプロジェクトの owner。GitHub のユーザー名には「_」が使えないので、GitHub のプロジェクトとぶつからない */
export const LOCAL_OWNER = "_local";

/** ローカルのプロジェクトか（owner か、プロジェクトの 1 件で見る） */
export function isLocalProject(project: string | { owner: string } | null | undefined): boolean {
  const owner = typeof project === "string" ? project : project?.owner;
  return owner === LOCAL_OWNER;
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
