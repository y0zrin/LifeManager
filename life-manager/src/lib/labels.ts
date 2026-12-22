// 画面に出すラベル（#268）。チームが作ったラベルは、名前の頭（種別: など）に関わらず出す。
// GitHub がリポジトリを作ったときに入れる 9 つ（bug など）は出さない
import type { GitHubLabel } from "./types";
import { ESTIMATE_PREFIX } from "./estimate";

/** GitHub がリポジトリを作ったときに入れるラベル */
export const GITHUB_DEFAULT_LABELS: ReadonlySet<string> = new Set([
  "bug",
  "documentation",
  "duplicate",
  "enhancement",
  "good first issue",
  "help wanted",
  "invalid",
  "question",
  "wontfix",
]);

/** 画面に出すラベル（GitHub のはじめの 9 つを外したもの） */
export function visibleLabels(labels: GitHubLabel[]): GitHubLabel[] {
  return labels.filter((l) => !GITHUB_DEFAULT_LABELS.has(l.name));
}

/** 一覧にないラベルが付いているか（アプリが「状態:」などをはじめて使うと、付けたときにラベルが作られる。一覧を読み直す合図。7-27） */
export function hasUnlistedLabel(listed: { name: string }[], got: { name: string }[]): boolean {
  const names = new Set(listed.map((l) => l.name));
  return got.some((l) => !names.has(l.name));
}

/** 送ったラベルが、GitHub から返ってきた Issue に全部付いているか（並びは見ない）。
 *  GitHub は、書き込みの権限がない人のラベルの変更を、エラーにせず捨てる */
export function labelsApplied(requested: string[], returned: { name: string }[]): boolean {
  const want = new Set(requested);
  const got = new Set(returned.map((l) => l.name));
  return want.size === got.size && [...want].every((name) => got.has(name));
}

/** 状態のラベルの頭 */
const STATUS_PREFIX = "状態:";

/**
 * 閉じるときに送るラベル: 状態を外したもの（GitHub で見たときに、閉じたのに「進行中」が残って見えないように。7-26）。
 * 状態が付いていなければ null（ラベルは送らない）。status は外した状態（元に戻すときに使う）
 */
export function labelsOnClose(names: string[]): { labels: string[] | null; status: string[] } {
  const status = names.filter((n) => n.startsWith(STATUS_PREFIX));
  return { labels: status.length > 0 ? names.filter((n) => !n.startsWith(STATUS_PREFIX)) : null, status };
}

/**
 * 開き直すときに送るラベル。状態がないとボードのどの区画にも入らないので「未整理」を付ける。
 * 閉じてすぐ「元に戻す」ときは、閉じる前の状態（before）に戻す。状態がもう付いていれば null（ラベルは送らない）
 */
export function labelsOnReopen(names: string[], before?: string[]): string[] | null {
  if (names.some((n) => n.startsWith(STATUS_PREFIX))) return null;
  const status = before ?? ["状態:未整理"];
  return status.length > 0 ? [...names, ...status] : null;
}

/** GitHub が、書き込む権限がないので断ったか（HTTP 403。レート制限の 403 は除く。7-19）。
 *  共同作業者でない人が公開のリポジトリに書いたときなどは、捨てずにこのエラーにする */
export function writeDenied(error: unknown): boolean {
  const message = String(error);
  return message.includes("HTTP 403") && !/rate limit|abuse/i.test(message);
}

/** カードの状態の選択で、移れる状態（ボードで決めた区画のうち、カードから選ぶもの） */
export const CARD_STATUS_TARGETS = ["状態:未整理", "状態:進行中", "状態:ブロック", "状態:いつか"] as const;

/**
 * タスク一覧のカード（PC。#311）に並べるラベル。見積（題の行に出す）と「種別:イシュー」（いつもの種別）を外す。
 * hideStatus のときは状態も外す（状態の選択に今の状態が出るので）
 */
export function cardLabels<T extends { name: string }>(labels: T[], hideStatus: boolean): T[] {
  return labels.filter((l) =>
    !l.name.startsWith(ESTIMATE_PREFIX) &&
    l.name !== "種別:イシュー" &&
    !(hideStatus && l.name.startsWith("状態:")));
}

/**
 * カードの状態の選択の選択肢。今の状態が移れる状態にないとき（未着手・チェック待ちなど）は、
 * 選択の欄に今の状態が出るように、その状態を選べない形で先頭に足す。状態がないときは、空の選択肢を足す
 */
export function statusChoices(current: string): { value: string; disabled: boolean }[] {
  const targets = CARD_STATUS_TARGETS.map((value) => ({ value, disabled: false }));
  if ((CARD_STATUS_TARGETS as readonly string[]).includes(current)) return targets;
  return [{ value: current, disabled: true }, ...targets];
}
