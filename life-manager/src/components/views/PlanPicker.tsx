import { useMemo, useState } from "react";
import type { GitHubIssue, GitHubUser } from "../../lib/types";
import type { PlanItem } from "../../lib/journalNotes";
import { isMemo } from "../../lib/journalMembers";
import { isSending } from "../../lib/issueRef";
import { tr } from "../../lib/i18n";
import { searchKey } from "../../lib/searchKey";
import { Avatar } from "../common/Avatar";
import { taskStatus } from "./JournalCalendar";
import { nickFull } from "../../lib/nickname";

interface PlanPickerProps {
  /** 開いているタスク */
  issues: GitHubIssue[];
  me: string;
  members: GitHubUser[];
  /** 今並べている予定（✓ を付ける） */
  plan: PlanItem[];
  /** 押したタスクを、予定に足す・外す */
  onToggle: (item: PlanItem) => void;
  /** 開いたら検索の欄に入れる（スマホでは、キーボードで一覧が隠れるので入れない） */
  autoFocus: boolean;
}

/** 1 つの組に出す数（多いときは検索で絞る） */
const LIMIT = 40;

/** 日誌の「明日の予定」に並べるタスクを選ぶ（開いているタスク。メモは除く。自分の担当が先。番号と題で探す。4-44 #341） */
export function PlanPicker({ issues, me, members, plan, onToggle, autoFocus }: PlanPickerProps) {
  const [q, setQ] = useState("");
  const groups = useMemo(() => {
    const word = searchKey(q).trim().replace(/^#/, "");
    const open = issues
      .filter((i) => i.state === "open" && !isSending(i.number) && !isMemo(i))
      .filter((i) => !word || String(i.number).startsWith(word) || searchKey(i.title).includes(word))
      .sort((a, b) => a.number - b.number);
    const mine = open.filter((i) => !!me && i.assignees.some((a) => a.login === me));
    const rest = open.filter((i) => !mine.includes(i));
    return { mine: mine.slice(0, LIMIT), rest: rest.slice(0, LIMIT), none: open.length === 0 };
  }, [issues, me, q]);

  function row(i: GitHubIssue) {
    const added = plan.some((p) => p.number === i.number);
    const { kind, status } = taskStatus(i);
    const who = i.assignees[0]?.login;
    return (
      <button key={i.number} type="button" className={`jv-pick-row${added ? " added" : ""}`} aria-pressed={added} onClick={() => onToggle({ number: i.number, title: i.title })} title={`#${i.number} ${i.title}`}>
        <span className={`jv-st k-${kind}`}>{status}</span>
        <span className="jv-no">#{i.number}</span>
        <span className="t">{i.title}</span>
        {who && <Avatar login={who} url={members.find((m) => m.login === who)?.avatar_url} className="jv-face" title={nickFull(who)} />}
        <span className="ok" aria-hidden="true">{added ? "✓" : ""}</span>
      </button>
    );
  }

  return (
    <div className="jv-pick">
      <input className="idm-input" value={q} onChange={(e) => setQ(e.target.value)} placeholder={tr("タスクを検索")} aria-label={tr("タスクを検索")} autoFocus={autoFocus} />
      {groups.mine.length > 0 && <small className="jv-pick-g">{tr("自分の担当")}</small>}
      {groups.mine.map(row)}
      {groups.rest.length > 0 && <small className="jv-pick-g">{tr("ほかのタスク")}</small>}
      {groups.rest.map(row)}
      {groups.none && <p className="jv-none">{tr("当てはまるタスクはありません")}</p>}
    </div>
  );
}
