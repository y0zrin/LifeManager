// スマホのタスクの詳細（1.1.1）: 上に題と今の状態、中に選んだタブの中身、下にタブと操作。
// コメントを書くパネルと、題と本文を直すパネルは、書きかけを持つ IssueDetailModal が出す
import { useContext, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { BoardColumn, CloseReason, GitHubIssue, WriteFailure } from "../../lib/types";
import { celebrateDone } from "../../lib/celebrate";
import { findIssues } from "../../lib/issueSearch";
import { issueRef } from "../../lib/issueRef";
import { statusLabelOf } from "../../lib/snack";
import { tr } from "../../lib/i18n";
import { Avatar } from "../common/Avatar";
import { closeReasonText } from "../common/CloseMenu";
import { DueChip } from "../common/DueChip";
import { EstimateChip } from "../common/EstimateChip";
import type { HistoryOrder } from "../common/IssueTimeline";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { PendingChip } from "../common/PendingChip";
import { IssueIndexContext, useParentOf } from "../common/SubIssueMarks";
import { PhoneBtn, PhoneRow, PhoneSeg, useHeightVar } from "./PhoneBar";
import { PhoneHead } from "./PhoneHead";
import { cardTags, statusLook, tagText } from "./PhoneCard";
import { StateSheet } from "./StateSheet";
import { nickFull } from "../../lib/nickname";

interface PhoneDetailProps<K extends string> {
  issue: GitHubIssue;
  allIssues: GitHubIssue[];
  columns: BoardColumn[];
  tabs: { key: K; label: string; count?: number }[];
  tab: K;
  onTab: (key: K) => void;
  children: ReactNode;
  onBack: () => void;
  onComment: () => void;
  onEdit: () => void;
  onAskHelp?: () => void;
  /** 履歴の並びと、コメントだけを出すか（「⋯」で選ぶ） */
  order: HistoryOrder;
  onOrder: (order: HistoryOrder) => void;
  commentsOnly: boolean;
  onCommentsOnly: (only: boolean) => void;
  onStatus: (n: number, label: string) => Promise<WriteFailure>;
  onPromote: (n: number) => void;
  onClose: (reason: CloseReason, original?: GitHubIssue) => Promise<WriteFailure>;
  onReopen: (undo?: boolean) => Promise<WriteFailure>;
}

export function PhoneDetail<K extends string>({
  issue, allIssues, columns, tabs, tab, onTab, children, onBack, onComment, onEdit, onAskHelp,
  order, onOrder, commentsOnly, onCommentsOnly, onStatus, onPromote, onClose, onReopen,
}: PhoneDetailProps<K>) {
  const { owner, repo } = useContext(IssueIndexContext);
  const parent = useParentOf(issue);
  const [sheet, setSheet] = useState<"state" | "more" | "duplicate" | null>(null);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const midRef = useRef<HTMLDivElement>(null);
  const footRef = useRef<HTMLDivElement>(null);
  const stateRef = useRef<HTMLDivElement>(null);
  // 知らせは、この画面の下の段のすぐ上に出す
  useHeightVar(footRef, "--phone-over");
  useLayoutEffect(() => {
    if (midRef.current) midRef.current.scrollTop = 0;
  }, [tab]);

  const open = issue.state === "open";
  const look = open
    ? statusLook(columns, statusLabelOf(issue))
    : { color: issue.state_reason === "not_planned" ? "var(--text-muted)" : "var(--accent-purple)", name: closeReasonText(issue.state_reason) };
  const todos = issue.body?.match(/- \[[ x]\]/g) ?? [];
  const checked = todos.filter((t) => t === "- [x]").length;
  const candidates = sheet === "duplicate" ? findIssues(allIssues.filter((i) => i.number !== issue.number && !!i.id), query) : [];

  async function close(reason: CloseReason, original?: GitHubIssue) {
    const from = stateRef.current?.getBoundingClientRect();
    setSheet(null);
    setBusy(true);
    try {
      const why = await onClose(reason, original);
      if (why === null && reason === "completed") celebrateDone(issueRef(issue.number), from, undefined, () => void onReopen(true));
    } finally {
      setBusy(false);
    }
  }
  const pick = (run: () => void) => () => {
    setSheet(null);
    run();
  };

  return (
    <div className="modal-content issue-modal idm-phone">
      <PhoneHead title={issueRef(issue.number)} owner={owner} name={repo} />
      <div className="idm-mid" ref={midRef}>
        <div className="ph-panel idm-top">
          <h2>{issue.title}</h2>
          {parent && <span className="pt-parent">↑ {parent.label} {parent.title}</span>}
          <div className="idm-meta">
            <span className="pt-pill" style={{ "--c": look.color } as CSSProperties}>{look.name}</span>
            {issue._pending && <PendingChip />}
            <DueChip issue={issue} compact />
            <EstimateChip issue={issue} bare />
            {issue.milestone && <span className="idm-meta-ms">🎯 {issue.milestone.title}</span>}
            {cardTags(issue).map((l) => <span key={l.name} className="pt-tag">{tagText(l.name)}</span>)}
            {(issue.assignees ?? []).map((a) => <Avatar key={a.login} login={a.login} url={a.avatar_url} title={nickFull(a.login)} className="avatar-md" />)}
          </div>
          {todos.length > 0 && (
            <div className="idm-checks">
              ☑ {checked}/{todos.length}
              <span aria-hidden="true"><i style={{ width: `${(checked / todos.length) * 100}%` }} /></span>
            </div>
          )}
        </div>
        {children}
      </div>

      <div className="phone-bar idm-foot" ref={footRef}>
        <PhoneRow>
          <PhoneSeg label={tr("Issue の詳細")} value={tab} onChange={onTab}
            items={tabs.map((t) => ({ key: t.key, label: <>{t.label}{!!t.count && <small>{t.count}</small>}</> }))} />
        </PhoneRow>
        <PhoneRow>
          <PhoneBtn size="icon" aria-label={tr("戻る")} onClick={onBack}><span className="bottom-nav-back">‹</span></PhoneBtn>
          <PhoneBtn size="wide" onClick={onComment}><span className="idm-say" aria-hidden="true">💬 </span><span className="phone-btn-text">{tr("コメント")}</span></PhoneBtn>
          {onAskHelp && open && issue.number > 0 && (
            <PhoneBtn size="icon" className="idm-sos" aria-label={tr("助けを求める")} onClick={onAskHelp}>🆘</PhoneBtn>
          )}
          <div className="idm-state" ref={stateRef}>
            {open ? (
              <PhoneBtn disabled={busy} onClick={() => setSheet("state")}>{tr("状態")} ▴</PhoneBtn>
            ) : (
              <PhoneBtn disabled={busy} onClick={() => void onReopen()}>{tr("再開")}</PhoneBtn>
            )}
          </div>
          <PhoneBtn size="icon" aria-label={tr("ほかの操作")} onClick={() => setSheet("more")}>⋯</PhoneBtn>
        </PhoneRow>
      </div>

      <StateSheet issue={sheet === "state" ? issue : null} columns={columns} onClose={() => setSheet(null)} onStatus={onStatus}
        onPromote={onPromote} onFinish={() => void close("completed")} />
      <MobileSheet open={sheet === "more"} title={issue.title} onClose={() => setSheet(null)}>
        <SheetOption icon="✏️" onClick={pick(onEdit)}>{tr("題と本文を編集")}</SheetOption>
        <SheetOption icon="💬" on={commentsOnly} onClick={pick(() => onCommentsOnly(!commentsOnly))}>{tr("履歴をコメントだけにする")}</SheetOption>
        <SheetOption icon="↕️" onClick={pick(() => onOrder(order === "newest" ? "oldest" : "newest"))}>
          {order === "newest" ? tr("履歴を古い順にする") : tr("履歴を新しい順にする")}
        </SheetOption>
        {issue.html_url && <SheetOption icon="🌐" onClick={pick(() => void openUrl(issue.html_url!).catch(() => {}))}>{tr("GitHub で開く")}</SheetOption>}
        {open && (
          <>
            <div className="m-sheet-line" />
            <SheetOption icon="⊘" note={tr("やらないことにした")} onClick={() => void close("not_planned")}>{tr("予定なしとして閉じる")}</SheetOption>
            <SheetOption icon="🔁" note={tr("同じ内容の Issue がある")} onClick={() => { setQuery(""); setSheet("duplicate"); }}>{tr("重複として閉じる…")}</SheetOption>
          </>
        )}
      </MobileSheet>
      <MobileSheet open={sheet === "duplicate"} title={tr("元の Issue を選ぶ")} onClose={() => setSheet(null)}>
        <div className="m-form">
          <input className="m-field" autoFocus value={query} placeholder={tr("番号かタイトルで探す（例：#12）")} onChange={(e) => setQuery(e.target.value)} />
        </div>
        {candidates.map((c) => (
          <SheetOption key={c.number} icon={c.state === "open" ? "○" : "✓"} note={issueRef(c.number)} onClick={() => void close("duplicate", c)}>{c.title}</SheetOption>
        ))}
      </MobileSheet>
    </div>
  );
}
