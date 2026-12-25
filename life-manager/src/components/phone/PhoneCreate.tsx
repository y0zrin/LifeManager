// スマホ: タスクを作るパネル。題と、よく使う 4 つ（種別・担当・期限・マイルストーン）だけ。ほかは「くわしく」で、一覧の作る欄へ
import { useEffect, useRef, useState } from "react";
import type { GitHubLabel, GitHubMilestone, GitHubUser } from "../../lib/types";
import { CREATE_EVENT, type CreateSeed, type TaskDraft } from "../../lib/create";
import { serializeGanttDates } from "../../lib/ganttParser";
import { newIssueLabels } from "../../lib/issueTemplates";
import { isEnter } from "../../lib/keys";
import { joinNames, labelText, labelValueText, tr } from "../../lib/i18n";
import { MobileSheet } from "../common/MobileSheet";
import { nick } from "../../lib/nickname";

const KIND = "種別:";
const STATUS = "状態:";
const FIRST_KIND = "種別:イシュー";

interface PhoneCreateProps {
  labels: GitHubLabel[];
  milestones: GitHubMilestone[];
  collaborators: GitHubUser[];
  currentUser: string;
  onCreate: (title: string, body: string, labels: string[], milestone: number | null, assignees?: string[]) => Promise<number>;
  /** 「くわしく」 */
  onMore: (draft: TaskDraft) => void;
}

export function PhoneCreate({ labels, milestones, collaborators, currentUser, onCreate, onMore }: PhoneCreateProps) {
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState(FIRST_KIND);
  const [assignee, setAssignee] = useState(currentUser);
  const [milestone, setMilestone] = useState<number | null>(null);
  const [due, setDue] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  // 種別のほかに付けておくラベル
  const [extra, setExtra] = useState<string[]>([]);
  const me = useRef(currentUser);
  me.current = currentUser;

  // 閉じても、書きかけの題は残す（ほかは、開いた画面に合わせて入れ直す）
  useEffect(() => {
    const show = (e: Event) => {
      const seed = (e as CustomEvent<CreateSeed>).detail;
      setKind(seed.labels?.find((l) => l.startsWith(KIND)) ?? FIRST_KIND);
      setExtra((seed.labels ?? []).filter((l) => !l.startsWith(KIND)));
      setAssignee(seed.assignee ?? me.current);
      setMilestone(seed.milestone ?? null);
      setDue("");
      setStatus(seed.status ?? null);
      setOpen(true);
    };
    window.addEventListener(CREATE_EVENT, show);
    return () => window.removeEventListener(CREATE_EVENT, show);
  }, []);

  const kinds = [...new Set([FIRST_KIND, "種別:バグ", kind, ...labels.map((l) => l.name).filter((n) => n.startsWith(KIND) && ![FIRST_KIND, "種別:バグ", "種別:ルーチン"].includes(n))])];
  const people = [currentUser, ...collaborators.map((c) => c.login).filter((l) => l !== currentUser)].filter(Boolean);
  const [, month, day] = due.split("-").map(Number);
  const draft = (): TaskDraft => ({
    title: title.trim(),
    labels: [...newIssueLabels().map((l) => (l.startsWith(KIND) ? kind : l.startsWith(STATUS) && status !== null ? status : l)).filter(Boolean), ...extra],
    assignees: assignee ? [assignee] : [],
    milestone,
    due,
  });

  function create() {
    const d = draft();
    if (!d.title) return;
    setOpen(false);
    setTitle("");
    // 期限だけを決めた時は、その日の 1 日の日程にする（コマンドの --due と同じ）
    onCreate(d.title, d.due ? serializeGanttDates(d.due, d.due) : "", d.labels, d.milestone, d.assignees.length > 0 ? d.assignees : undefined).catch(() => {
      // 送れなかったタスクは、一覧に「送れませんでした」で残る（「もう一度」「やめる」）
    });
  }

  return (
    <MobileSheet open={open} title={status ? tr("「{state}」にタスクを作る", { state: labelValueText(status) }) : tr("タスクを作る")} onClose={() => setOpen(false)}>
      <div className="m-form">
        <input className="m-field" autoFocus value={title} placeholder={tr("題")} aria-label={tr("題")} enterKeyHint="done"
          onChange={(e) => setTitle(e.target.value)} onKeyDown={(e) => isEnter(e) && create()} />
        <div className="m-chips">
          <label className={`m-chip m-pick${kind !== FIRST_KIND ? " on" : ""}`}>
            {labelValueText(kind)}
            <select value={kind} aria-label={tr("種別")} onChange={(e) => setKind(e.target.value)}>
              {kinds.map((k) => <option key={k} value={k}>{labelValueText(k)}</option>)}
            </select>
          </label>
          {people.length > 0 && (
            <label className={`m-chip m-pick${assignee ? " on" : ""}`}>
              {assignee ? tr("担当: {name}", { name: assignee === currentUser ? tr("自分") : nick(assignee) }) : tr("担当なし")}
              <select value={assignee} aria-label={tr("担当")} onChange={(e) => setAssignee(e.target.value)}>
                <option value="">{tr("担当なし")}</option>
                {people.map((p) => <option key={p} value={p}>{p === currentUser ? tr("自分（{login}）", { login: nick(p) }) : nick(p)}</option>)}
              </select>
            </label>
          )}
          <label className={`m-chip m-pick${due ? " on" : ""}`}>
            {due ? tr("期限: {date}", { date: `${month}/${day}` }) : tr("期限")}
            <input type="date" value={due} aria-label={tr("期限")} onChange={(e) => setDue(e.target.value)} />
          </label>
          {milestones.length > 0 && (
            <label className={`m-chip m-pick${milestone !== null ? " on" : ""}`}>
              {milestones.find((m) => m.number === milestone)?.title ?? tr("マイルストーン")}
              <select value={milestone ?? ""} aria-label={tr("マイルストーン")} onChange={(e) => setMilestone(e.target.value ? Number(e.target.value) : null)}>
                <option value="">{tr("マイルストーンなし")}</option>
                {milestones.map((m) => <option key={m.number} value={m.number}>{m.title}</option>)}
              </select>
            </label>
          )}
        </div>
        {extra.length > 0 && <p className="m-text">🏷 {joinNames(extra.map(labelText))}</p>}
        <div className="m-form-row">
          <button type="button" className="m-sub" onClick={() => { setOpen(false); setTitle(""); onMore(draft()); }}>{tr("くわしく")}</button>
          <button type="button" className="m-go" disabled={!title.trim()} onClick={create}>{tr("作成")}</button>
        </div>
      </div>
    </MobileSheet>
  );
}
