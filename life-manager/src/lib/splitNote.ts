// 見出しのかっこの中を、ツールチップに移すために分ける（情報の引き算。#313）
// 「状態ごと（件数）」→ 見出し「状態ごと」・ツールチップ「件数」。英語の「By status (count)」、中国語の「按状态（数量）」も同じ形

/** 末尾のかっこの中を分ける。かっこがなければ note は null */
export function splitNote(text: string): { head: string; note: string | null } {
  const m = /^(.*?)\s*[（(]([^（）()]*)[）)]\s*$/.exec(text);
  return m && m[1] ? { head: m[1], note: m[2] } : { head: text, note: null };
}

/** trx の文（<0>…</0> の印が入った文字）から、印を外した文にする（ツールチップに入れるとき） */
export function plainText(text: string): string {
  return text.replace(/<\/?\d+>/g, "");
}

/** 全体を囲むかっこを外す（「（プロジェクトごとに個別設定）」→「プロジェクトごとに個別設定」。ツールチップに入れるとき。#318）。
 *  最初のかっこが途中で閉じる文（「（A）と（B）」）は、全体を囲んでいないので、そのまま（#347） */
export function unparen(text: string): string {
  const t = text.trim();
  const opens = "（(";
  const closes = "）)";
  if (t.length < 2 || !opens.includes(t[0]) || !closes.includes(t[t.length - 1])) return text;
  let depth = 0;
  for (let i = 0; i < t.length; i++) {
    if (opens.includes(t[i])) depth++;
    else if (closes.includes(t[i]) && --depth === 0 && i < t.length - 1) return text;
  }
  return depth === 0 ? t.slice(1, -1).trim() : text;
}

/** trx の文の <n>…</n> の中だけを、印を外して返す。なければ null（「<0>名前</0><1>説明</1>」の説明をツールチップに入れるとき。#318） */
export function slotText(text: string, n: number): string | null {
  const m = new RegExp(`<${n}>([\\s\\S]*?)</${n}>`).exec(text);
  return m ? plainText(m[1]).trim() || null : null;
}

/** trx の文から <n>…</n> を除き、残りを印を外して返す（「見出し <0>説明</0>」の見出しだけを出すとき。#318） */
export function withoutSlot(text: string, n: number): string {
  return plainText(text.replace(new RegExp(`<${n}>[\\s\\S]*?</${n}>`), "")).trim();
}
