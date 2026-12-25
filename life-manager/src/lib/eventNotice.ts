// タスクの書き込みと一緒に送れない通知（プルリク・レビュー・リリース・マージでの達成）を、操作が済んだ後に Discord へ送る（#587）。
// 送るのは操作した人のアプリ。送れなくても、操作は済んでいるので画面は止めない（失敗は discord-failed で届く）
import { invoke } from "./invoke";
import { mentioned } from "./nickname";
import { excerpt, nameList } from "./noticeText";
import type { PullSummary, ReviewEvent } from "./pulls";
import type { Release } from "./releases";
import type { EventNotice, EventType } from "./types";

/** 細かい種類（カードの印と色）、リンク先、@ で呼ぶ人（GitHub のユーザー名） */
export interface NoticeMore {
  event?: string;
  url?: string;
  calls?: string[];
}
/** 通知を作る。送らない設定なら null */
export type MakeEventNotice = (event: EventType, title: string, text: string, more?: NoticeMore) => EventNotice | null;

let maker: { repo: string; make: MakeEventNotice } | null = null;
const keyOf = (owner: string, repo: string) => `${owner}/${repo}`;

/** 開いているリポジトリの設定で、通知を作る関数を入れ替える */
export function setEventNotifier(owner: string, repo: string, make: MakeEventNotice) {
  maker = { repo: keyOf(owner, repo), make };
}

/** number は、タスクかプルリクの番号（なければ 0） */
export function notifyEvent(owner: string, repo: string, number: number, event: EventType, title: string, text: string, more?: NoticeMore) {
  // 操作している間に、ほかのリポジトリへ切り替えた時は送らない（設定が違う）
  const notice = maker?.repo === keyOf(owner, repo) ? maker.make(event, title, text, more) : null;
  if (notice) invoke("send_event_notice", { owner, repo, notice, number }).catch(console.error);
}

type Pull = Pick<PullSummary, "number" | "title" | "html_url">;

export function notifyPullOpened(owner: string, repo: string, pull: Pull & Pick<PullSummary, "draft">, reviewers: string[]) {
  notifyEvent(owner, repo, pull.number, "pull", pull.title, pull.draft ? "下書きのプルリクを作成しました" : "プルリクを作成しました", { event: "pull_opened", url: pull.html_url });
  if (reviewers.length) notifyReviewAsked(owner, repo, pull, reviewers);
}

export function notifyPullMerged(owner: string, repo: string, pull: Pull, closes: number[]) {
  const text = closes.length ? `マージしました（${closes.map((n) => `#${n}`).join("、")} も完了）` : "マージしました";
  notifyEvent(owner, repo, pull.number, "pull", pull.title, text, { event: "pull_merged", url: pull.html_url });
}

export function notifyReviewAsked(owner: string, repo: string, pull: Pull, reviewers: string[]) {
  notifyEvent(owner, repo, pull.number, "review", pull.title, `${nameList(reviewers)} にレビューを依頼しました`, { event: "review_requested", url: pull.html_url, calls: reviewers });
}

const REVIEWED: Record<ReviewEvent, string> = { APPROVE: "承認しました", REQUEST_CHANGES: "修正を依頼しました", COMMENT: "レビューのコメント" };

export function notifyReviewed(owner: string, repo: string, pull: Pull & Pick<PullSummary, "user">, kind: ReviewEvent, body: string) {
  const text = [REVIEWED[kind], excerpt(body)].filter(Boolean).join("\n");
  const calls = [...(pull.user ? [pull.user.login] : []), ...mentioned(body)];
  notifyEvent(owner, repo, pull.number, "review", pull.title, text, { event: kind === "APPROVE" ? "review_approved" : "review_done", url: pull.html_url, calls });
}

export function notifyPullComment(owner: string, repo: string, pull: Pull, body: string) {
  notifyEvent(owner, repo, pull.number, "comment_added", pull.title, excerpt(body), { url: pull.html_url, calls: mentioned(body) });
}

/** 行に付けたコメント。続けて付けることが多いので、待ってからまとめて送る */
export function notifyLineComment(owner: string, repo: string, pull: Pull, path: string, line: number, body: string) {
  notifyEvent(owner, repo, pull.number, "comment_added", pull.title, `\`${path.split("/").pop()}\` ${line} 行目: ${excerpt(body)}`, { event: "line_comment", url: pull.html_url, calls: mentioned(body) });
}

export function notifyRelease(owner: string, repo: string, release: Pick<Release, "name" | "tag_name" | "body" | "html_url">) {
  notifyEvent(owner, repo, 0, "release", release.name || release.tag_name, ["リリースを公開しました", excerpt(release.body)].filter(Boolean).join("\n"), { event: "release_published", url: release.html_url });
}
