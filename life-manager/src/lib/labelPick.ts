// 作る欄（タスク・ルーチン）で、ラベルを項目ごとに選ぶ（#606）。
// 種別・状態・優先は 1 つだけ、セクションとほかのラベルはいくつでも選べる。見積もりは lib/estimate.ts の withEstimate で付ける
import { DEFAULT_COLUMNS } from "./board";
import { ESTIMATE_PREFIX } from "./estimate";
import { labelCategories } from "./labelCategory";
import { inCategory, SECTION_PREFIX } from "./section";
import type { GitHubLabel } from "./types";

export const KIND_PREFIX = "種別:";
export const STATUS_PREFIX = "状態:";
export const PRIORITY_PREFIX = "優先:";
export const ROUTINE_KIND = "種別:ルーチン";

export interface LabelOption {
  name: string;
  /** ラベルの色（# なし）。まだリポジトリにないラベルは null（作るときに GitHub が作る） */
  color: string | null;
}

export interface LabelOptions {
  kind: LabelOption[];
  status: LabelOption[];
  section: LabelOption[];
  priority: LabelOption[];
  other: LabelOption[];
}

const KINDS = ["種別:イシュー", "種別:バグ", "種別:メモ"];
const PRIORITIES = ["優先:低", "優先:中", "優先:高"];
const STATUSES = DEFAULT_COLUMNS.map((c) => c.key);

/** 決まった名前を先に、その並びで。ほかは元の並びのまま後ろへ */
function ordered(options: LabelOption[], order: string[]): LabelOption[] {
  const at = (o: LabelOption) => (order.includes(o.name) ? order.indexOf(o.name) : order.length);
  return [...options].sort((a, b) => at(a) - at(b));
}

/**
 * 項目ごとの選択肢。選んでいるラベルは、リポジトリになくても選択肢に入れる（テンプレートのラベルなど）。
 * routine のときは種別が「ルーチン」に決まっているので、種別は出さない（前から付いているほかの種別は、外せるように「ほか」へ入れる）
 */
export function labelOptions(available: GitHubLabel[], selected: string[], routine = false): LabelOptions {
  const colors = new Map(available.map((l) => [l.name, l.color]));
  const groups = labelCategories(available);
  const pick = (prefix: string): LabelOption[] => {
    const names = groups.find((c) => c.prefix === prefix)?.labels.map((l) => l.name) ?? [];
    return [...new Set([...names, ...selected.filter((n) => inCategory(n, prefix))])].map((name) => ({ name, color: colors.get(name) ?? null }));
  };
  const kinds = pick(KIND_PREFIX);
  for (const name of KINDS.slice(0, 2)) if (!kinds.some((k) => k.name === name)) kinds.push({ name, color: null });
  const known = [KIND_PREFIX, STATUS_PREFIX, PRIORITY_PREFIX, SECTION_PREFIX, ESTIMATE_PREFIX];
  const isOther = (n: string) => !known.some((p) => inCategory(n, p)) || (routine && n.startsWith(KIND_PREFIX) && n !== ROUTINE_KIND);
  const rest = groups.filter((c) => !known.includes(c.prefix)).flatMap((c) => c.labels.map((l) => l.name));
  return {
    kind: routine ? [] : ordered(kinds.filter((k) => k.name !== ROUTINE_KIND || selected.includes(k.name)), KINDS),
    status: ordered(pick(STATUS_PREFIX), STATUSES),
    section: pick(SECTION_PREFIX),
    priority: ordered(pick(PRIORITY_PREFIX), PRIORITIES),
    other: [...new Set([...rest, ...selected.filter(isOther)])].map((name) => ({ name, color: colors.get(name) ?? null })),
  };
}

/** 項目の中で選んでいるラベル（なければ ""） */
export function pickedIn(selected: string[], prefix: string): string {
  return selected.find((n) => inCategory(n, prefix)) ?? "";
}

/** 項目のラベルを 1 つに付け替える（"" は、付けない）。ほかの項目と並びはそのまま */
export function pickOne(selected: string[], prefix: string, name: string): string[] {
  const at = selected.findIndex((n) => inCategory(n, prefix));
  const rest = selected.filter((n) => !inCategory(n, prefix));
  if (!name) return rest;
  if (at < 0) return [...rest, name];
  return [...rest.slice(0, at), name, ...rest.slice(at)];
}

/** 付ける・外す */
export function toggleLabel(selected: string[], name: string): string[] {
  return selected.includes(name) ? selected.filter((n) => n !== name) : [...selected, name];
}
