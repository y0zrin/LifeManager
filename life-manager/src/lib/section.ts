// セクション（だれの仕事か: プログラマー・デザイナー・プランナー・その他 など）のラベル。「セクション:プログラマー」の形。
// 1.0 より前の「分野:」のラベル（仕事・学習 など）も、セクションとして読む（絞り込み・付箋・メモ・まとめ方）
import { labelText, tr } from "./i18n";

export const SECTION_PREFIX = "セクション:";
const OLD_PREFIX = "分野:";

/** セクションのラベルか（前の「分野:」も） */
export function isSectionLabel(name: string): boolean {
  return name.startsWith(SECTION_PREFIX) || name.startsWith(OLD_PREFIX);
}

/** ラベルの名前から、画面に出すセクションの名前（「セクション:プログラマー」→「プログラマー」。今の言語に訳す） */
export function sectionOf(name: string): string {
  if (name.startsWith(SECTION_PREFIX)) return tr(name.slice(SECTION_PREFIX.length));
  if (name.startsWith(OLD_PREFIX)) return tr(name.slice(OLD_PREFIX.length));
  return name;
}

/** 一覧のまとまりの見出し。セクションは値だけ（カードの札と同じ「デザイナー」）、ほかは「状態:進行中」の形のまま（7-27） */
export function groupHeading(title: string): string {
  return isSectionLabel(title) ? sectionOf(title) : labelText(title);
}

/** ラベルの種類（「種別:」「状態:」など）に入るか。セクションは前の「分野:」も入れる */
export function inCategory(name: string, prefix: string): boolean {
  return prefix === SECTION_PREFIX ? isSectionLabel(name) : name.startsWith(prefix);
}
