// コメントを編集できるか（#567）。Rust の marks.rs の is_fixed_comment と同じ決まり（同じ見本 fixtures/comments.json を、両方のテストで読む）
import type { GitHubComment } from "./types";

/** 作業を止めた・引き継いだときに Issue に書くコメントの、続きのブランチのところ（受け取る人は、このブランチで続ける） */
export const CONTINUE_ON = /続きはブランチ「([^」]+)」にあります。/;
/** 引き継ぎのコメント（作業をする の「引き継ぐ」が書く） */
export const HANDOVER = /^@([\w-]+) さんに引き継ぎます。/;

/** アプリが決まった形で読み取るコメントか（🆘・解決・引き継ぎ・作業を止めた）。編集すると読めなくなる */
export const isFixedComment = (body: string) => body.includes("<!-- lm:") || CONTINUE_ON.test(body) || HANDOVER.test(body);

/** 自分が書いた、編集してよい文か */
export const isMyPlainComment = (login: string | undefined, me: string, body: string) =>
  !!login && !!me && login.toLowerCase() === me.toLowerCase() && !isFixedComment(body);

/** 編集できるコメントか（自分のもの・もう送ったもの。つながらない時に編集して、送信待ちのものは、もう一度編集できる） */
export const canEditComment = (c: GitHubComment, me: string) =>
  c.id > 0 && !c._sending && !c._failed && isMyPlainComment(c.user?.login, me, c.body ?? "");
