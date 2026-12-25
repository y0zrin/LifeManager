// メンバーのニックネーム（#267）。自分の分を自分で登録し（config/members.yaml）、チームの全員の画面に表示する。
// データの中の名前は GitHub のユーザー名のままにして、画面に出す所で nick() を通す。GitHub に書く文の @ は、ユーザー名のまま（通知が届かなくなる）
import { tr } from "./i18n";

/** 入力欄の上限（Rust の NICKNAME_MAX と同じ） */
export const NICKNAME_MAX = 20;

export type Nicknames = Record<string, string>;

/** 小文字のユーザー名 → ニックネーム（GitHub のユーザー名は、大文字と小文字を区別しない） */
let names = new Map<string, string>();
/** 見分けがつかないニックネーム（ほかの人と同じ・ほかの人のユーザー名と同じ）。ユーザー名を並べて出す */
let unclear = new Set<string>();

const same = (text: string) => text.normalize("NFKC").toLowerCase();

/** 開いているリポジトリのニックネームを入れ替える */
export function setNicknames(next: Nicknames) {
  names = new Map(Object.entries(next).map(([login, name]) => [login.toLowerCase(), name]));
  const count = new Map<string, number>();
  for (const name of names.values()) count.set(same(name), (count.get(same(name)) ?? 0) + 1);
  unclear = new Set([...names].filter(([login, name]) => count.get(same(name))! > 1 || (same(name) !== login && names.has(same(name)))).map(([login]) => login));
}

/** 登録されているニックネーム（なければ ""） */
export function nicknameOf(login: string): string {
  return names.get(login.toLowerCase()) ?? "";
}

/** ニックネームとユーザー名（「はな（suzuki-hana）」）。登録がなければユーザー名 */
export function nickFull(login: string): string {
  const name = nicknameOf(login);
  return name && name !== login ? tr("{name}（{login}）", { name, login }) : login;
}

/** 画面に出す名前。登録がなければユーザー名 */
export function nick(login: string): string {
  return unclear.has(login.toLowerCase()) ? nickFull(login) : nicknameOf(login) || login;
}

/** チームに送る文（Discord）に書く名前。画面の言語に関係なく、日本語の形にする */
export function plainName(login: string): string {
  const name = nicknameOf(login) || login;
  return unclear.has(login.toLowerCase()) && name !== login ? `${name}（${login}）` : name;
}

/** 今のニックネームの表（中身が変わると別のものになるので、useMemo の依存に使う） */
export const nicknameTable = () => names;

/** 保存できる形（1 行にし、先頭の @ を外す。Rust の clean_nickname と同じ考え方で、見えない字は Rust が外す） */
export function cleanNickname(text: string): string {
  return text.replace(/\s+/g, " ").trim().replace(/^[@＠]+/, "").trim();
}

/** 名前の頭の 1 文字（画像がないときの丸） */
export function initialOf(login: string): string {
  return ([...nick(login)][0] ?? "").toUpperCase();
}

const MENTION = /(^|[^A-Za-z0-9_.+/@-])@([A-Za-z0-9](?:[A-Za-z0-9-]{0,38}))(?![A-Za-z0-9_/])/g;
const replaceMentions = (text: string, show: (login: string) => string) =>
  names.size === 0 ? text : text.replace(MENTION, (all, before: string, login: string) => (nicknameOf(login) ? `${before}@${show(login)}` : all));

/** 文の中の「@ユーザー名」を、ニックネームにする（表示だけに使う） */
export const nickMentions = (text: string) => replaceMentions(text, nick);

/** チームに送る文（Discord）の「@ユーザー名」を、ニックネームにする */
export const plainMentions = (text: string) => replaceMentions(text, plainName);

/** 文の中で @ で呼んでいる人（コードの中と、引用した文は見ない） */
export function mentioned(text: string): string[] {
  const own = text.replace(/```[\s\S]*?(```|$)/g, "").replace(/`[^`\n]*`/g, "").replace(/^\s*>.*$/gm, "");
  return [...own.matchAll(MENTION)].map((m) => m[2]);
}

const cacheKey = (owner: string, repo: string) => `nicknames:${owner}/${repo}`.toLowerCase();

/** 前に読んだニックネーム（開いてすぐの、読み込みが終わるまでの間に出す） */
export function cachedNicknames(owner: string, repo: string): Nicknames {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(cacheKey(owner, repo)) ?? "{}");
    return Object.fromEntries(Object.entries(value ?? {}).filter((e): e is [string, string] => typeof e[1] === "string"));
  } catch {
    return {};
  }
}

export function cacheNicknames(owner: string, repo: string, next: Nicknames) {
  try {
    if (Object.keys(next).length > 0) localStorage.setItem(cacheKey(owner, repo), JSON.stringify(next));
    else localStorage.removeItem(cacheKey(owner, repo));
  } catch {
    // 覚えられなくても、読み込めば出る
  }
}

const lastKey = (login: string) => `nickname-last:${login.toLowerCase()}`;

/** 最後に登録した自分のニックネーム（別のリポジトリで登録する時に、入力欄に入れておく） */
export function lastNickname(login: string): string {
  try {
    return localStorage.getItem(lastKey(login)) ?? "";
  } catch {
    return "";
  }
}

export function rememberNickname(login: string, name: string) {
  try {
    if (name) localStorage.setItem(lastKey(login), name);
    else localStorage.removeItem(lastKey(login));
  } catch {
    // 覚えられなくても、登録はできている
  }
}
