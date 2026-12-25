// Discord に送る通知の中身（#586）。だれが・どのタスクに・何をしたか。送る時の形（カード・まとめ方）は Rust の notify/card.rs。
// チームに送る文なので、アプリの言語に関係なく日本語で書く（#256）
import { visibleBody } from "./bodyMarks";
import { plainMentions, plainName } from "./nickname";
import { parseHelp } from "./help";
import type { EventNotice, GitHubIssue, GitHubMilestone } from "./types";

/** 操作 1 回の中身。text は何をしたか（コメントなら、その中身） */
export interface NoticeWhat {
  title: string;
  text: string;
  /** リンク先（なければ、番号のタスク） */
  url?: string;
  /** チャンネルの全員を呼ぶ */
  everyone?: boolean;
  /** @ で呼ぶ人の、Discord のユーザー ID */
  calls?: string[];
}

/** 操作した人 */
export interface NoticeWho {
  login: string;
  avatar: string;
}

const ICON: Record<string, string> = {
  issue_created: "📝",
  routine_created: "📋",
  issue_closed: "✅",
  issue_reopened: "🔄",
  status_changed: "🔀",
  comment_added: "💬",
  todo_toggled: "☑",
  issue_promoted: "⬆",
  issue_updated: "✏",
  help_asked: "🆘",
  help_done: "✅",
  pull_opened: "🔃",
  pull_merged: "🟣",
  review_requested: "👀",
  review_approved: "👍",
  review_done: "📝",
  line_comment: "💬",
  release_published: "🏷",
  milestone_cleared: "🏁",
};

/** 操作と一緒に Rust へ渡す通知。message は、カードを読めない前のバージョンが送る 1 行（「{issue}」は送れた後の番号になる） */
export function buildNotice(event: string, what: NoticeWhat, who: NoticeWho): EventNotice {
  const line = what.text.split("\n").find((l) => l.trim()) ?? "";
  return {
    message: `${ICON[event]} {issue} ${what.title}${line ? `: ${[...line].slice(0, 80).join("")}` : ""}`,
    channels: ["discord"],
    card: {
      event,
      icon: ICON[event],
      title: what.title,
      text: what.text,
      who: who.login ? plainName(who.login) : "",
      login: who.login,
      avatar: who.avatar,
      url: what.url ?? "",
      everyone: what.everyone ?? false,
      calls: what.calls ?? [],
    },
  };
}

const EXCERPT_CHARS = 500;
const EXCERPT_LINES = 12;

/** コメントの中身を、Discord で読める形にする（見えない印を除き、画像は文字にし、長ければ切る） */
export function excerpt(body: string): string {
  const text = plainMentions(visibleBody(body))
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, (_, alt: string) => (alt.trim() ? `🖼 ${alt.trim()}` : "🖼 画像"))
    .replace(/<img\b[^>]*>/gi, "🖼 画像")
    .replace(/^(\s*)[-*] \[ \] /gm, "$1☐ ")
    .replace(/^(\s*)[-*] \[[xX]\] /gm, "$1☑ ")
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
  const lines = text.split("\n");
  let out = lines.slice(0, EXCERPT_LINES).join("\n");
  if ([...out].length > EXCERPT_CHARS) out = [...out].slice(0, EXCERPT_CHARS).join("");
  if (out === text) return out;
  out = out.trimEnd() + "…";
  // コードの途中で切れたら閉じる（閉じないと、後ろが全部コードになる）
  return (out.match(/^\s*```/gm) ?? []).length % 2 === 1 ? `${out}\n\`\`\`` : out;
}

/** 状態の変更（ラベルの名前から）。「 → 」は Rust の card.rs と同じ（続けて変えた時に、初めと最後をつなぐ） */
export function statusText(before: string | undefined, after: string): string {
  const name = (label: string | undefined) => label?.split(":")[1] || "未分類";
  return `${name(before)} → ${name(after)}`;
}

/** 本文の Todo の数（Todo がなければ ""） */
export function todoText(body: string): string {
  const total = (body.match(/- \[[ xX]\]/g) ?? []).length;
  return total ? `Todo ${(body.match(/- \[[xX]\]/g) ?? []).length} / ${total}` : "";
}

/** 名前を並べる（日本語のまま） */
export const nameList = (logins: string[]) => logins.map(plainName).join("、");

/** 🆘 の中身（困っていることと、一緒に送ったブランチや失敗した git） */
export function helpText(body: string): string {
  const { to, message, items } = parseHelp(body);
  return [to.length ? `${nameList(to)} に助けを求めています` : "", excerpt(message), ...items.map((i) => `- ${i}`)].filter(Boolean).join("\n");
}

/** 作った時の文（担当を付けて作ったら、担当も出す） */
export function createdText(text: string, assignees: string[] | null | undefined, me: string): string {
  const others = (assignees ?? []).filter((login) => login.toLowerCase() !== me.toLowerCase());
  return others.length ? `${text}\n担当: ${nameList(others)}` : text;
}

/** タスクの編集で、新しく担当になった人 */
export function newAssignees(before: Pick<GitHubIssue, "assignees"> | undefined, after: string[] | undefined): string[] {
  const was = new Set((before?.assignees ?? []).map((a) => a.login.toLowerCase()));
  return (after ?? []).filter((login) => !was.has(login.toLowerCase()));
}

/** タスクの編集で変わった所。変わった所がなければ "" */
export function updatedText(
  before: Pick<GitHubIssue, "title" | "body" | "labels" | "assignees" | "milestone"> | undefined,
  updates: { title?: string; body?: string; labels?: string[]; assignees?: string[]; milestone?: number | null },
  milestones: Pick<GitHubMilestone, "number" | "title">[],
): string {
  if (!before) return "変更しました";
  const lines: string[] = [];
  if (updates.title !== undefined && updates.title !== before.title) lines.push(`題を変更しました（前の題: ${before.title}）`);
  if (updates.assignees) {
    const was = (before.assignees ?? []).map((a) => a.login);
    if ([...was].sort().join() !== [...updates.assignees].sort().join()) {
      lines.push(updates.assignees.length ? `担当: ${nameList(updates.assignees)}` : "担当を外しました");
    }
  }
  if (updates.milestone !== undefined && (updates.milestone || null) !== (before.milestone?.number ?? null)) {
    const title = milestones.find((m) => m.number === updates.milestone)?.title;
    lines.push(updates.milestone ? `マイルストーン: ${title ?? updates.milestone}` : "マイルストーンを外しました");
  }
  if (updates.labels) {
    const was = before.labels.map((l) => l.name);
    const added = updates.labels.filter((n) => !was.includes(n)).map((n) => `＋${n}`);
    const removed = was.filter((n) => !updates.labels!.includes(n)).map((n) => `－${n}`);
    if (added.length + removed.length) lines.push(`ラベル: ${[...added, ...removed].join("　")}`);
  }
  if (updates.body !== undefined && updates.body !== (before.body ?? "")) {
    // ガントの日程などは、本文の見えない印に入っている
    const seen = visibleBody(updates.body).trim() !== visibleBody(before.body ?? "").trim();
    lines.push(seen ? "本文を変更しました" : "日程や進み具合を変更しました");
  }
  return lines.join("\n");
}
