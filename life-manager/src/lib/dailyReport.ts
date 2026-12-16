/**
 * 日報（4-6 #154・詳細設計 4.5）。日誌（journal/日付.md）から、リーダーへ送る短い文と、ファイルで出す形を作る。
 * チームやリーダーに渡す文なので、日本語のまま（訳さない。日誌の見出しと同じ）
 */

/** 日誌から読んだもの */
export interface JournalParts {
  /** 「## ノート」の中身（なければ空） */
  notes: string;
  /** 「## 完了」の行（「#12 ジャンプ」の形。セクションのラベルは外す） */
  closed: string[];
  /** 「## メモ」の行 */
  memos: string[];
  /** 「## 統計」の「進行中: N」（なければ null） */
  inProgress: number | null;
  /** 「## 明日の予定」の行（4-44 #341） */
  plan: string[];
}

export interface DailyReportInput extends JournalParts {
  /** YYYY-MM-DD */
  date: string;
  /** 送る人の名前 */
  user: string;
}

const WEEKDAYS = ["日", "月", "火", "水", "木", "金", "土"];

/** 「2026-10-02（金）」 */
function dayLabel(date: string): string {
  const [y, m, d] = date.split("-").map(Number);
  const day = new Date(y, m - 1, d);
  return Number.isNaN(day.getTime()) ? date : `${date}（${WEEKDAYS[day.getDay()]}）`;
}

/** 日誌の行「- [#12] ジャンプ (セクション:プログラマー)」→「#12 ジャンプ」 */
function itemOf(line: string): string {
  return line
    .replace(/^- /, "")
    .replace(/^\[(#\d+)\]/, "$1")
    .replace(/ \((セクション|分野):[^)]*\)$/, "")
    .trim();
}

/** 日誌の Markdown を、節ごとに読む */
export function parseJournal(md: string): JournalParts {
  const parts: JournalParts = { notes: "", closed: [], memos: [], inProgress: null, plan: [] };
  const notes: string[] = [];
  let section = "";
  for (const line of md.replace(/\r\n/g, "\n").split("\n")) {
    if (line.startsWith("## ")) {
      section = line.slice(3).trim();
      continue;
    }
    if (line.startsWith("# ")) continue;
    if (section === "ノート") {
      notes.push(line);
      continue;
    }
    if (!line.startsWith("- ") || line.trim() === "- なし") continue;
    if (section === "完了") parts.closed.push(itemOf(line));
    else if (section === "メモ") parts.memos.push(itemOf(line));
    else if (section === "明日の予定") parts.plan.push(itemOf(line));
    else if (section === "統計") {
      const m = line.match(/^- 進行中: (\d+)/);
      if (m) parts.inProgress = Number(m[1]);
    }
  }
  parts.notes = notes.join("\n").trim();
  return parts;
}

/** 日報の文。ないもの（ノート・終えたタスク・メモ・進行中が 0・明日の予定）は行を出さない */
export function buildDailyReport({ date, user, notes, closed, memos, inProgress, plan }: DailyReportInput): string {
  const lines = [`【日報】${dayLabel(date)} ${user}`.trimEnd()];
  const n = notes.trim();
  if (n) lines.push(n.includes("\n") ? `ノート:\n${n}` : `ノート: ${n}`);
  if (closed.length > 0) lines.push(`終えたタスク: ${closed.join("、")}`);
  if (memos.length > 0) lines.push(`作ったメモ: ${memos.join("、")}`);
  if (inProgress) lines.push(`進行中: ${inProgress} 件`);
  if (plan.length > 0) lines.push(`明日の予定: ${plan.join("、")}`);
  return lines.join("\n");
}

/** 日誌の「## ノート」を notes にする（空なら節ごと外す）。置き場所は最初の節の上（Rust の replace_notes と同じ） */
export function withNotes(md: string, notes: string): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const kept: string[] = [];
  let inNotes = false;
  for (const line of lines) {
    if (line.startsWith("## ")) inNotes = line.slice(3).trim() === "ノート";
    if (!inNotes) kept.push(line);
  }
  const text = notes.replace(/\r\n/g, "\n").trim();
  if (!text) return kept.join("\n");
  const at = kept.findIndex((l) => l.startsWith("## "));
  const block = ["## ノート", text, ""];
  if (at < 0) return [...kept, "", ...block].join("\n");
  return [...kept.slice(0, at), ...block, ...kept.slice(at)].join("\n");
}

/** 日誌の「## 明日の予定」を plan にする（空なら節ごと外す）。置き場所は「## ノート」のすぐ下（なければ最初の節の上。4-44 #341） */
export function withPlan(md: string, plan: { number: number; title: string }[]): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const kept: string[] = [];
  let inPlan = false;
  for (const line of lines) {
    if (line.startsWith("## ")) inPlan = line.slice(3).trim() === "明日の予定";
    if (!inPlan) kept.push(line);
  }
  if (plan.length === 0) return kept.join("\n");
  const at = kept.findIndex((l) => l.startsWith("## ") && l.slice(3).trim() !== "ノート");
  const block = ["## 明日の予定", ...plan.map((p) => `- [#${p.number}] ${p.title}`), ""];
  if (at < 0) return [...kept, "", ...block].join("\n");
  return [...kept.slice(0, at), ...block, ...kept.slice(at)].join("\n");
}

/** メールのアプリを開く mailto:（件名は 1 行目。本文が長いときは切って「…」） */
export function mailtoUrl(report: string, max = 1800): string {
  const [subject, ...rest] = report.split("\n");
  const url = (body: string) => `mailto:?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body.replace(/\n/g, "\r\n"))}`;
  let body = rest.join("\n");
  if (url(body).length <= max) return url(body);
  while (body.length > 0 && url(`${body}…`).length > max) body = body.slice(0, Math.floor(body.length * 0.9));
  return url(`${body}…`);
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/** 印刷（PDF に保存）する HTML。日誌の Markdown（題・節・箇条書き・ふつうの行）をそのまま組む */
export function journalHtml(md: string, date: string): string {
  const body: string[] = [];
  let list = false;
  const closeList = () => {
    if (list) body.push("</ul>");
    list = false;
  };
  for (const line of md.replace(/\r\n/g, "\n").split("\n")) {
    if (line.startsWith("- ")) {
      if (!list) body.push("<ul>");
      list = true;
      body.push(`<li>${escapeHtml(line.slice(2))}</li>`);
      continue;
    }
    closeList();
    if (line.startsWith("# ")) body.push(`<h1>${escapeHtml(line.slice(2))}</h1>`);
    else if (line.startsWith("## ")) body.push(`<h2>${escapeHtml(line.slice(3))}</h2>`);
    else if (line.trim()) body.push(`<p>${escapeHtml(line)}</p>`);
  }
  closeList();
  const style =
    "body{font-family:'Yu Gothic UI','Meiryo',sans-serif;color:#000;margin:24px;line-height:1.6}" +
    "h1{font-size:20px;margin:0 0 12px}h2{font-size:15px;margin:18px 0 6px;border-bottom:1px solid #999}" +
    "p{margin:2px 0;white-space:pre-wrap}ul{margin:0;padding-left:20px}";
  return `<!doctype html><html lang="ja"><head><meta charset="utf-8"><title>日誌_${escapeHtml(date)}</title><style>${style}</style></head><body>${body.join("")}</body></html>`;
}
