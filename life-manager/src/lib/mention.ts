// コメントの欄の @ の候補（#565）。文の中の「@…」を見つけ、チームの仲間から候補を選び、選んだ人のユーザー名を文に入れる。
// 入れるのは GitHub のユーザー名（ニックネームのまま送ると、GitHub の通知が相手に届かない）
import { nicknameOf } from "./nickname";
import { searchKey } from "./searchKey";

export interface MentionToken {
  /** @ の位置 */
  start: number;
  /** カーソルの位置 */
  end: number;
  /** @ のあとに入力した字 */
  query: string;
}

/** GitHub のユーザー名の長さの上限 */
const LOGIN_MAX = 39;

/** カーソルのすぐ前の、入力の途中の「@…」。メールアドレスのように、英数字のすぐあとにある @ は入れない（Rust の mentions_of と同じ） */
export function mentionAt(text: string, caret: number): MentionToken | null {
  const head = text.slice(0, caret);
  const start = Math.max(head.lastIndexOf("@"), head.lastIndexOf("＠"));
  if (start < 0) return null;
  const query = head.slice(start + 1);
  if (query.length > LOGIN_MAX || /\s/.test(query)) return null;
  if (start > 0 && /[A-Za-z0-9_.+/@＠-]/.test(head[start - 1])) return null;
  return { start, end: caret, query };
}

/** 比べる時の形: 全角と半角、大文字と小文字、カタカナとひらがなを同じに見て、空白を外す */
const key = (text: string) => searchKey(text).replace(/\s+/g, "").replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));

/**
 * 候補（ニックネームかユーザー名に、入力した字が入っている人）。頭から合う人を先に、その中では first（この会話にいる人）を先に並べる。
 * 日本語の変換の途中は「けn」のように後ろに英字が残るので、合う人がいなければ、その英字を外して探す
 */
export function mentionCandidates<T extends { login: string }>(query: string, people: T[], first: string[] = []): T[] {
  const talking = first.map((l) => l.toLowerCase());
  const place = (p: T) => {
    const at = talking.indexOf(p.login.toLowerCase());
    return at < 0 ? talking.length : at;
  };
  const find = (q: string) => {
    const hits: { p: T; head: boolean }[] = [];
    for (const p of people) {
      const names = [key(p.login), key(nicknameOf(p.login))];
      if (names.some((n) => n.includes(q))) hits.push({ p, head: names.some((n) => n !== "" && n.startsWith(q)) });
    }
    return hits.sort((a, b) => Number(b.head) - Number(a.head) || place(a.p) - place(b.p)).map((h) => h.p);
  };
  const q = key(query);
  const found = find(q);
  const kana = q.replace(/([ぁ-ん])[a-z]{1,2}$/, "$1");
  return found.length > 0 || kana === q ? found : find(kana);
}

/** 選んだ人のユーザー名を入れた文と、次のカーソルの位置（名前のあとに空白を 1 つ入れる） */
export function applyMention(text: string, token: MentionToken, login: string): { text: string; caret: number } {
  const after = text.slice(token.end);
  const name = `@${login}${/^[ 　]/.test(after) ? "" : " "}`;
  return { text: text.slice(0, token.start) + name + after, caret: token.start + login.length + 2 };
}

/** 返事の書き始め: 文の頭に「@ユーザー名 」を入れる（もう呼んでいる時と、ボットのコメントには入れない） */
export function withMention(text: string, login: string): string {
  if (/\[bot\]$/i.test(login)) return text;
  const called = new RegExp(`(^|[^A-Za-z0-9_.+/@-])@${login}(?![A-Za-z0-9_/-])`, "i").test(text);
  return called ? text : `@${login} ${text}`;
}
