import { useRef, useState, type CSSProperties } from "react";
import type { GitHubIssue, WriteFailure } from "../../lib/types";
import { motionOn } from "../../lib/motion";
import { celebrateDone } from "../../lib/celebrate";
import { LabelBadge } from "./LabelBadge";
import { IssueSendState, isUnsent } from "./Sending";
import { PendingChip } from "./PendingChip";
import { ParentMark, SubIssueBadge } from "./SubIssueMarks";
import { DueChip } from "./DueChip";
import { EstimateChip } from "./EstimateChip";
import { issueRef } from "../../lib/issueRef";
import { ESTIMATE_PREFIX } from "../../lib/estimate";
import { cardLabels, statusChoices } from "../../lib/labels";
import { Avatar } from "./Avatar";
import { isMobile } from "../../lib/platform";
import { tr, localeTag, labelValueText } from "../../lib/i18n";

export function IssueCard({
  issue,
  onClose,
  onReopen,
  onPromote,
  onStatusChange,
  onSelect,
  depth = 0,
  picking = false,
  pickable = false,
  picked = false,
  onTogglePick,
  selected = false,
  index = 0,
  fresh = false,
}: {
  issue: GitHubIssue;
  onClose: (n: number) => Promise<WriteFailure>;
  /** 開き直す（undo は、閉じた知らせの「元に戻す」。閉じる前の状態に戻す） */
  onReopen: (n: number, undo?: boolean) => Promise<WriteFailure>;
  onPromote: (n: number) => void;
  onStatusChange: (n: number, status: string) => void;
  onSelect?: (n: number) => void;
  /** 親子でまとめたときの深さ（子は親の下に字下げし、「↑ 親」の印は出さない） */
  depth?: number;
  /** 「☑ 選ぶ」のあいだ（押すと選ぶ・外す。操作のボタンは隠す。スマホ） */
  picking?: boolean;
  /** 選ぶチェックをいつも出す（PC。カードを押すと、いつもどおり詳細を開く） */
  pickable?: boolean;
  picked?: boolean;
  onTogglePick?: (n: number) => void;
  /** 右の欄に詳細を出している（PC のタスク） */
  selected?: boolean;
  /** 一覧の何番目か（画面に入るとき、順に出す） */
  index?: number;
  /** 新しく入った（メモを投入したときなど）。上から入って少し光る */
  fresh?: boolean;
}) {
  // 完了を押したあと: キラキラとスタンプ（重ねの側）→ しぼんで消える → 閉じる（動きを使わないときは、すぐ閉じる）
  const [leaving, setLeaving] = useState<"none" | "stamp" | "shrink">("none");
  const cardRef = useRef<HTMLDivElement>(null);
  // 「元に戻す」（#232）: まだ閉じていなければ止める。閉じたあとなら、閉じ終わるのを待ってから開き直す
  const closeTimers = useRef<number[]>([]);
  const closing = useRef<Promise<WriteFailure> | null>(null);
  function finish(button: HTMLElement) {
    if (leaving !== "none") return;
    const comeBack = () => {
      if (cardRef.current) cardRef.current.style.height = "";
      setLeaving("none");
    };
    const close = () => {
      const work = onClose(issue.number);
      closing.current = work;
      // 閉じられなかったら、お祝いを消して、カードを元の所へ戻す（7-34）
      void work.then((why) => {
        if (why === null) return;
        cancel();
        comeBack();
      });
    };
    const undo = () => {
      closeTimers.current.forEach((t) => window.clearTimeout(t));
      closeTimers.current = [];
      comeBack();
      const done = closing.current;
      closing.current = null;
      if (done) void done.then((why) => (why === null ? onReopen(issue.number, true) : why));
    };
    const cancel = celebrateDone(`#${issue.number}`, button, undefined, undo);
    if (!motionOn()) {
      close();
      return;
    }
    setLeaving("stamp");
    closeTimers.current = [
      window.setTimeout(() => {
        const el = cardRef.current;
        if (el) el.style.height = `${el.offsetHeight}px`;
        requestAnimationFrame(() => setLeaving("shrink"));
      }, 600),
      // 画面を移っても閉じるように、ここで呼ぶ
      window.setTimeout(close, 950),
    ];
  }

  const isMemo = issue.labels.some((l) => l.name === "種別:メモ");
  const currentStatus = issue.labels.find((l) => l.name.startsWith("状態:"))?.name || "";
  const dateStr = new Date(issue.created_at).toLocaleDateString(localeTag());

  const todoMatch = issue.body?.match(/- \[[ x]\]/g);
  const todoTotal = todoMatch?.length || 0;
  const todoDone = issue.body?.match(/- \[x\]/g)?.length || 0;
  // 本文の抜き出し（ガントの日程などの見えない印 <!-- … --> は出さない）
  // 本文の頭。スマホは、チェックの行（- [ ] …）を除く（下の「☑ 2/4」で数を出すので）。#208
  const excerpt = (issue.body ?? "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .split("\n")
    .filter((line) => !isMobile || !/^\s*[-*] \[[ xX]\]/.test(line))
    .join("\n")
    .trim();

  // 送っているあいだ・送れなかった仮の Issue（まだ番号がない）: 押しても開かない
  const unsent = isUnsent(issue);
  // PC は、見れば分かるものを出さない（作った日・本文・絵文字。操作は題の行へ。#311）。スマホは今のまま
  const lean = !isMobile;
  const showActions = !picking && !unsent;
  // 状態の選択を出すときは、状態のラベルを並べない（選択の欄に今の状態が出る）
  const statusInline = lean && showActions && issue.state === "open";

  // 操作（完了・再開・昇華・状態）。PC は小さくして題の行の右に置く（ボタンは記号だけ。名前は title と aria-label）
  const actions = (
    <div className={`issue-card-actions${lean ? " issue-card-actions--inline" : ""}`}>
      {issue.state === "open" ? (
        <button className="btn-sm" onClick={(e) => finish(e.currentTarget)} disabled={leaving !== "none"}
          title={lean ? tr("完了") : undefined} aria-label={lean ? tr("完了") : undefined}>{lean ? "✓" : tr("完了")}</button>
      ) : (
        <button className="btn-sm" onClick={() => onReopen(issue.number)}
          title={lean ? tr("再開") : undefined} aria-label={lean ? tr("再開") : undefined}>{lean ? "↺" : tr("再開")}</button>
      )}
      {isMemo && issue.state === "open" && (
        <button className="btn-sm" onClick={() => onPromote(issue.number)}
          title={lean ? tr("昇華") : undefined} aria-label={lean ? tr("昇華") : undefined}>{lean ? "⤴" : tr("昇華")}</button>
      )}
      {issue.state === "open" && (lean ? (
        <select
          className="btn-sm"
          value={currentStatus}
          onChange={(e) => onStatusChange(issue.number, e.target.value)}
          aria-label={tr("状態")}
          style={{ fontSize: "var(--font-xs)" }}
        >
          {statusChoices(currentStatus).map((c) => (
            <option key={c.value} value={c.value} disabled={c.disabled}>{c.value ? labelValueText(c.value) : tr("状態")}</option>
          ))}
        </select>
      ) : (
        <select
          className="btn-sm"
          value={currentStatus}
          onChange={(e) => onStatusChange(issue.number, e.target.value)}
          style={{ fontSize: "var(--font-xs)" }}
        >
          <option value="">{tr("状態変更...")}</option>
          <option value="状態:未整理">{tr("未整理")}</option>
          <option value="状態:進行中">{tr("進行中")}</option>
          <option value="状態:ブロック">{tr("ブロック")}</option>
          <option value="状態:いつか">{tr("いつか")}</option>
        </select>
      ))}
    </div>
  );

  function handleCardClick(e: React.MouseEvent) {
    if (unsent) return;
    if ((e.target as HTMLElement).closest("button, select, input, [data-todo-progress]")) return;
    if (picking) onTogglePick?.(issue.number);
    else onSelect?.(issue.number);
  }

  return (
    <div ref={cardRef}
      className={`issue-card${lean ? " issue-card--lean" : ""}${depth > 0 ? " issue-card--child" : ""}${picked ? " issue-card--picked" : ""}${selected ? " issue-card--selected" : ""}${fresh ? " issue-card--fresh" : ""}${leaving !== "none" ? " issue-card--done" : ""}${leaving === "shrink" ? " issue-card--leaving" : ""}${issue._sending ? " issue-card--sending" : ""}${issue._failed ? " issue-card--failed" : ""}`}
      onClick={handleCardClick} data-issue={issue.number}
      style={{
        cursor: (onSelect || picking) && !unsent ? "pointer" : "default",
        marginLeft: depth > 0 ? `${Math.min(depth, 3) * 28}px` : undefined,
        // 順に出るときの番号と、並べ替えで動かすときの名前（CSS の --i・--vt-name）
        "--i": index,
        "--vt-name": `issue-${issue.number}`,
      } as CSSProperties}>
      {depth === 0 && <ParentMark issue={issue} />}
      <div className="issue-card-header">
        <div style={{ flex: 1 }}>
          {(picking || pickable) && (
            <input type="checkbox" className="issue-card-pick" checked={picked} disabled={unsent}
              onChange={() => onTogglePick?.(issue.number)} aria-label={tr("{issueRef} を選ぶ", { issueRef: issueRef(issue.number) })} />
          )}
          <span className="issue-card-number">{issueRef(issue.number)}</span>
          {issue._pending && <PendingChip />}
          <strong>{issue.title}</strong>
          <IssueSendState issue={issue} />
          {issue.milestone && (
            <span style={{ color: "var(--text-muted)", fontSize: "var(--font-xs)", marginLeft: "8px" }}
              title={lean ? tr("マイルストーン") : undefined}>
              {lean ? issue.milestone.title : `📌 ${issue.milestone.title}`}
            </span>
          )}
          <SubIssueBadge issue={issue} />
          <DueChip issue={issue} compact={lean} />
          <EstimateChip issue={issue} bare={lean} />
        </div>
        {lean ? showActions && actions : <span className="issue-card-date">{dateStr}</span>}
      </div>

      {!lean && excerpt && (
        <p className="issue-card-body">
          {excerpt.length > (isMobile ? 70 : 120) ? excerpt.substring(0, isMobile ? 70 : 120) + "..." : excerpt}
        </p>
      )}

      {todoTotal > 0 && (
        <div data-todo-progress style={{ fontSize: "var(--font-xs)", color: "var(--text-muted)", margin: "4px 0" }}
          title={lean ? `${tr("タスク:")} ${todoDone}/${todoTotal}` : undefined}>
          {isMobile ? "☑ " : ""}{todoDone}/{todoTotal}
          <div style={{ width: "100px", height: "4px", background: "var(--border-default)", borderRadius: "2px", display: "inline-block", marginLeft: "6px", verticalAlign: "middle" }}>
            <div style={{ width: `${(todoDone / todoTotal) * 100}%`, height: "100%", background: "var(--accent-green)", borderRadius: "2px" }} />
          </div>
        </div>
      )}

      <div className="issue-card-labels">
        {/* 見積もりは上の「📏 3」で出すので、ラベルには並べない */}
        {(lean ? cardLabels(issue.labels, statusInline) : issue.labels.filter((l) => !l.name.startsWith(ESTIMATE_PREFIX))).map((l) => (
          <LabelBadge key={l.name} name={l.name} color={l.color} short />
        ))}
        {issue.assignees && issue.assignees.length > 0 && (
          <span style={{ display: "inline-flex", alignItems: "center", gap: "2px", marginLeft: "4px" }}>
            {issue.assignees.map((a) => (
              <Avatar key={a.login} login={a.login} url={a.avatar_url} title={a.login} className="avatar-md" />
            ))}
          </span>
        )}
      </div>

      {!lean && showActions && actions}
    </div>
  );
}
