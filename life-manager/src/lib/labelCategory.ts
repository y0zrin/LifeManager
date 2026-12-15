// ラベルの区分（種別・状態・優先・セクション・見積・チームが足した区分・そのほか）。設定のラベルのタブ（#281）、
// Issue の詳細でラベルを選ぶ組、「表示するタスク」の区分がみな使う（#282）。区分はラベルの名前の頭（「工程:企画」の「工程」）から読む
import type { GitHubLabel } from "./types";
import { ESTIMATE_PREFIX } from "./estimate";
import { inCategory } from "./section";
import { visibleLabels } from "./labels";
import { tr } from "./i18n";

export interface LabelCategory {
  /** 名前の頭（「種別:」など）。そのほかは "" */
  prefix: string;
  /** 画面に出す区分の名前（今の言語） */
  name: string;
  /** 決まった区分か（そのほかも true） */
  builtin: boolean;
  labels: GitHubLabel[];
  /** 区分の「＋」で作れるか（見積は、タスクに見積もりを付けたときに作るので false） */
  canAdd: boolean;
}

/** 決まった区分（この並びで出す） */
export const BUILTIN_CATEGORIES = ["種別", "状態", "優先", "セクション", "見積"] as const;

/** 足した区分に使えない名前（決まった区分・前の「分野」・そのほか。今の言語の名前もあとで足す） */
const RESERVED_NAMES = [...BUILTIN_CATEGORIES, "分野", "そのほか"];

/** 「X:Y」の X（足した区分の名前）。値がない・「:」がない・決まった区分（分野も）なら null */
function customName(name: string): string | null {
  const i = name.indexOf(":");
  if (i <= 0 || !name.slice(i + 1).trim()) return null;
  const head = name.slice(0, i);
  return RESERVED_NAMES.includes(head) ? null : head;
}

/**
 * ラベルを区分に分ける。並びは 種別・状態・優先・セクション（前の「分野:」も）・見積 → 足した区分（名前の順）→ そのほか。
 * 決まった区分は、ラベルがなくても出す（その区分の「＋」で作れるように）。足した区分は、ラベルがあるものだけ。
 * GitHub がはじめに作る 9 つ（bug など）は、どの区分にも入れない
 */
export function labelCategories(labels: GitHubLabel[]): LabelCategory[] {
  const shown = visibleLabels(labels);
  const builtin: LabelCategory[] = BUILTIN_CATEGORIES.map((key) => {
    const prefix = `${key}:`;
    return { prefix, name: tr(key), builtin: true, labels: shown.filter((l) => inCategory(l.name, prefix)), canAdd: prefix !== ESTIMATE_PREFIX };
  });
  const rest = shown.filter((l) => !builtin.some((c) => inCategory(l.name, c.prefix)));
  const names = [...new Set(rest.map((l) => customName(l.name)).filter((n): n is string => n !== null))].sort((a, b) => a.localeCompare(b, "ja"));
  const custom: LabelCategory[] = names.map((n) => ({ prefix: `${n}:`, name: n, builtin: false, labels: rest.filter((l) => customName(l.name) === n), canAdd: true }));
  const other = rest.filter((l) => customName(l.name) === null);
  return [...builtin, ...custom, { prefix: "", name: tr("そのほか"), builtin: true, labels: other, canAdd: true }];
}

/** チームが足した区分だけ（「表示するタスク」で、決まった区分のあとに出す。#282） */
export function addedCategories(labels: GitHubLabel[]): LabelCategory[] {
  return labelCategories(labels).filter((c) => !c.builtin);
}

/** GitHub のラベルの名前の長さの上限（字数） */
export const LABEL_NAME_MAX = 50;

/**
 * 足す区分の名前と、はじめのラベルの名前をたしかめる。作れなければ、わけの文（作れるなら null）。
 * 空・「:」を含む・今ある区分（決まった区分・分野・そのほか、足した区分。今の言語の名前も）と同じ・ラベルの名前（区分:値）が 50 字より長い
 */
export function validateCategoryName(name: string, value: string, categories: LabelCategory[]): string | null {
  const n = name.trim();
  if (!n) return tr("区分の名前を入れてください");
  if (/[:：]/.test(n)) return tr("区分の名前に「:」は使えません");
  const taken = new Set([...RESERVED_NAMES, ...RESERVED_NAMES.map((r) => tr(r)), ...categories.map((c) => c.name)].map((x) => x.toLowerCase()));
  if (taken.has(n.toLowerCase())) return tr("「{name}」の区分はもうあります", { name: n });
  const length = [...`${n}:${value.trim()}`].length;
  if (length > LABEL_NAME_MAX) return tr("ラベルの名前は 50 字までです（今は {length} 字）", { length });
  return null;
}

/** ラベルの名前の頭（区分のラベルなら「セクション:」「分野:」など。そのほかは ""） */
export function prefixOf(name: string, category: LabelCategory): string {
  if (!category.prefix) return "";
  const i = name.indexOf(":");
  return i < 0 ? "" : name.slice(0, i + 1);
}
