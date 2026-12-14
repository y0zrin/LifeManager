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
