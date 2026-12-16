import { useState, useEffect, useCallback, useMemo, useRef, type ReactElement, type ReactNode } from "react";
import type { GitHubIssue, GitHubMilestone, GitHubUser } from "../../lib/types";
import { daysUntil } from "../../lib/due";
import { JournalCalendar, calendarMilestones, calendarTasks, fromYmd, md, taskStatus, ymd, type CalTask } from "./JournalCalendar";
import { joinNames, tr, trx, weekdayShort } from "../../lib/i18n";
import { withNotes, withPlan } from "../../lib/dailyReport";
import { JournalShare, type JournalShareActions } from "./JournalShare";
import { Avatar } from "../common/Avatar";
import { Markdown } from "../common/Markdown";
import { buildPersonNotes, latestPlans, parsePersonNotes, planDays, type LatestPlans, type PersonNotes, type PlanItem } from "../../lib/journalNotes";
import { memberDay } from "../../lib/journalMembers";
import { useDismiss } from "../../hooks/useDismiss";
import { PlanPicker } from "./PlanPicker";

interface TimelineViewProps {
  issues: GitHubIssue[];
  closedIssues: GitHubIssue[];
  milestones: GitHubMilestone[];
  /** ログインしている人（自分の担当の帯に、ふちをつける。自分のノートの札を見分ける） */
  me: string;
  /** 札に出す人（GitHub のコラボレーター。ローカルのプロジェクトは空で、札を出さない。4-43 #340） */
  members: GitHubUser[];
  onGenerateJournal: (date: string) => Promise<string>;
  onGetJournal: (date: string) => Promise<string>;
  onListJournalDates: () => Promise<string[]>;
  /** その日の、人のノート */
  onGetNotes: (date: string) => Promise<PersonNotes[]>;
  /** 自分のノートを保存する。返すのは保存したノート */
  onSaveNotes: (date: string, notes: string) => Promise<string>;
  onSelectIssue: (n: number) => void;
  /** 日報を送る・ファイルで出す（ローカルのプロジェクトのときだけ。4-6 #154） */
  share?: JournalShareActions;
}


/** 人のノートを、一覧の中で置き換える（空なら外す。名前の順） */
function putPerson(list: PersonNotes[], person: string, body: string): PersonNotes[] {
  const rest = list.filter((n) => n.person !== person);
  return body ? [...rest, { person, body }].sort((a, b) => a.person.localeCompare(b.person)) : rest;
}

/** 予定の並びが同じか（番号の順で比べる） */
function samePlan(a: PlanItem[], b: PlanItem[]): boolean {
  return a.length === b.length && a.every((p, i) => p.number === b[i].number);
}

/** 帯の色の順（予定の並び） */
const KIND_ORDER = { prog: 0, check: 1, block: 2, todo: 3, done: 4 } as const;

/** スマホ・せまい窓か（カレンダーを点で書き、日誌を下に並べる） */
function useNarrow(query = "(max-width: 900px)"): boolean {
  const [narrow, setNarrow] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = (e: MediaQueryListEvent) => setNarrow(e.matches);
    mq.addEventListener("change", on);
    setNarrow(mq.matches);
    return () => mq.removeEventListener("change", on);
  }, [query]);
  return narrow;
}

/**
 * 日誌: 左にカレンダー（タスクの期間の帯・マイルストーンの期限 🎯・日誌を書いた日の 📓）とその日の予定、右にその日の日誌（4-44 #341。スマホとせまい窓は縦に並べる）。
 * 日誌は 1 日 1 つ（リポジトリの journal/日付.md）。「更新」でその日の動きから作り直す。
 * ノートは人ごとのファイル（journal/日付/ログイン名.md）で、自分の札で書いて保存する。上の札で、メンバーの日誌に切り替える（4-43 #340）。
 * 自分の札で「明日の予定」にタスクを並べると、次の日（7 日先まで）の「この日の予定」の先頭に出る（タスクの日程や担当は変えない）
 */
export function TimelineView({ issues, closedIssues, milestones, me, members, onGenerateJournal, onGetJournal, onListJournalDates, onGetNotes, onSaveNotes, onSelectIssue, share }: TimelineViewProps) {
  const [selectedDate, setSelectedDate] = useState(ymd(new Date()));
  const [month, setMonth] = useState(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), 1);
  });
  const [journalDates, setJournalDates] = useState<Set<string>>(new Set());
  const [journalContent, setJournalContent] = useState("");
  const [loading, setLoading] = useState(false);
  const [generating, setGenerating] = useState(false);
  /** その日の、人のノート */
  const [people, setPeople] = useState<PersonNotes[]>([]);
  /** 書きかけの自分のノート（null は、保存したものと同じ） */
  const [draft, setDraft] = useState<string | null>(null);
  const [savingNotes, setSavingNotes] = useState(false);
  /** 書きかけの明日の予定（null は、保存したものと同じ） */
  const [planDraft, setPlanDraft] = useState<PlanItem[] | null>(null);
  /** 「＋ タスクを選ぶ」の一覧を出している */
  const [picking, setPicking] = useState(false);
  /** 前の日までに決めた予定（この日の予定の先頭に出す） */
  const [planned, setPlanned] = useState<LatestPlans | null>(null);
  /** 見ている日誌（"team" はチーム全体、ほかは人のログイン名） */
  const [who, setWho] = useState("team");
  /** 読んだ日の、人のノート（前に決めた予定を探すときに読み直さない） */
  const notesCache = useRef(new Map<string, PersonNotes[]>());
  const pickRef = useRef<HTMLDivElement>(null);
  const closePicker = useCallback(() => setPicking(false), []);
  useDismiss(pickRef, picking, closePicker);
  const narrow = useNarrow();
  // 2 列（左にカレンダーと予定、右に日誌）にするのは、日誌の列に幅がとれる窓のとき
  const roomy = useNarrow("(min-width: 1180px)");
  const today = ymd(new Date());

  function extractNotes(md: string): string {
    // 日誌の見出し（GitHub に日本語で書いてある。訳さない）
    const marker = "## ノート\n";
    const idx = md.indexOf(marker);
    if (idx < 0) return "";
    const rest = md.substring(idx + marker.length);
    const nextSection = rest.indexOf("\n## ");
    const body = nextSection >= 0 ? rest.substring(0, nextSection) : rest;
    return body.trimEnd();
  }

  // 親が描き直すたびに関数が作り直されても読み直さないよう、最新の関数を覚えておく（書きかけのノートが消えないように）
  const getJournalRef = useRef(onGetJournal);
  getJournalRef.current = onGetJournal;
  const listDatesRef = useRef(onListJournalDates);
  listDatesRef.current = onListJournalDates;
  const getNotesRef = useRef(onGetNotes);
  getNotesRef.current = onGetNotes;
  /** 今出している日（読み終わる前に日を変えたら、前の日の結果は捨てる） */
  const shownDate = useRef(selectedDate);

  // 日誌がある日（📓）
  useEffect(() => {
    let alive = true;
    void listDatesRef.current().then((dates) => {
      if (alive) setJournalDates(new Set(dates));
    });
    return () => {
      alive = false;
    };
  }, []);

  /** 日誌を読めた・作れた日を、📓 の日に足す */
  const markJournal = useCallback((date: string) => {
    setJournalDates((prev) => (prev.has(date) ? prev : new Set(prev).add(date)));
  }, []);

  const fetchJournal = useCallback(async (date: string) => {
    shownDate.current = date;
    setLoading(true);
    const [content, notes] = await Promise.all([
      getJournalRef.current(date).catch(() => ""),
      getNotesRef.current(date).catch((): PersonNotes[] => []),
    ]);
    notesCache.current.set(date, notes);
    if (shownDate.current !== date) return;
    setJournalContent(content);
    setPeople(notes);
    setDraft(null);
    setPlanDraft(null);
    setPicking(false);
    if (content) markJournal(date);
    setLoading(false);
  }, [markJournal]);

  useEffect(() => {
    fetchJournal(selectedDate);
  }, [selectedDate, fetchJournal]);

  // 前に決めた予定: 前の 7 日のうち日誌のある日を、新しい順に、予定が見つかるまで読む
  useEffect(() => {
    let alive = true;
    setPlanned(null);
    void (async () => {
      for (const day of planDays(selectedDate)) {
        if (!notesCache.current.has(day)) {
          if (!journalDates.has(day)) continue;
          const list = await getNotesRef.current(day).catch((): PersonNotes[] => []);
          if (!alive) return;
          notesCache.current.set(day, list);
        }
        if (notesCache.current.get(day)!.some((n) => parsePersonNotes(n.body).plan.length > 0)) break;
      }
      if (alive) setPlanned(latestPlans(selectedDate, (day) => notesCache.current.get(day)));
    })();
    return () => {
      alive = false;
    };
  }, [selectedDate, journalDates]);

  /** 日を選ぶ（ほかの月の日なら、カレンダーもその月へ） */
  function selectDate(date: string) {
    setSelectedDate(date);
    const d = fromYmd(date);
    setMonth((m) => (m.getFullYear() === d.getFullYear() && m.getMonth() === d.getMonth() ? m : new Date(d.getFullYear(), d.getMonth(), 1)));
  }

  function moveDay(delta: number) {
    const d = fromYmd(selectedDate);
    d.setDate(d.getDate() + delta);
    selectDate(ymd(d));
  }

  function moveMonth(delta: number) {
    setMonth((m) => new Date(m.getFullYear(), m.getMonth() + delta, 1));
  }

  async function handleGenerate() {
    setGenerating(true);
    try {
      const content = await onGenerateJournal(selectedDate);
      setJournalContent(content);
      markJournal(selectedDate);
    } catch {
      // handled by useGitHub setStatus
    } finally {
      setGenerating(false);
    }
  }

  async function handleSaveNotes() {
    const text = notesText;
    const planNow = planDraft;
    const date = selectedDate;
    setSavingNotes(true);
    try {
      // その日の日誌がなければ、先に作る（ローカルのプロジェクトは、日誌がないとノートを保存できない。📓 と日報の元にもなる）
      if (!journalContent) {
        const content = await onGenerateJournal(date);
        if (shownDate.current === date) setJournalContent(content);
        markJournal(date);
      }
      const saved = await onSaveNotes(date, buildPersonNotes(text, myPlan));
      if (me) notesCache.current.set(date, putPerson(notesCache.current.get(date) ?? people, me, saved));
      if (shownDate.current === date) {
        if (me) setPeople((prev) => putPerson(prev, me, saved));
        else void fetchJournal(date);
        // 保存しているあいだに書き足したものは残す
        setDraft((d) => (d === text ? null : d));
        setPlanDraft((p) => (p === planNow ? null : p));
      }
    } catch {
      // handled by useGitHub setStatus
    } finally {
      setSavingNotes(false);
    }
  }

  // ノートセクションを除いたMarkdownを返す
  function stripNotesSection(md: string): string {
    // 日誌の見出し（GitHub に日本語で書いてある。訳さない）
    const marker = "## ノート\n";
    const idx = md.indexOf(marker);
    if (idx < 0) return md;
    const before = md.substring(0, idx);
    const rest = md.substring(idx + marker.length);
    const nextSection = rest.indexOf("\n## ");
    if (nextSection >= 0) {
      return before.trimEnd() + rest.substring(nextSection);
    }
    return before.trimEnd();
  }

  // 自分のノート（保存したもの）と、書きかけ
  const mine = useMemo(() => parsePersonNotes(people.find((n) => n.person === me)?.body ?? ""), [people, me]);
  const notesText = draft ?? mine.note;
  const myPlan = planDraft ?? mine.plan;
  const notesDirty = (draft !== null && draft !== mine.note) || (planDraft !== null && !samePlan(planDraft, mine.plan));
  const byNumber = useMemo(() => new Map([...closedIssues, ...issues].map((i) => [i.number, i])), [issues, closedIssues]);

  /** 明日の予定にタスクを足す・外す */
  function togglePlan(item: PlanItem) {
    setPlanDraft((prev) => {
      const now = prev ?? mine.plan;
      return now.some((p) => p.number === item.number) ? now.filter((p) => p.number !== item.number) : [...now, item];
    });
  }
  // 1.1 より前の、チームで 1 つのノート（日誌のファイルの「## ノート」）
  const legacyNote = extractNotes(journalContent);

  // 札の人: 自分を先頭に、メンバー、その日にノートを書いた人（ローカルのプロジェクトは札を出さない）
  const chipPeople = useMemo(() => {
    if (members.length === 0) return [];
    const list: string[] = [];
    const add = (login: string) => {
      if (login && !list.includes(login)) list.push(login);
    };
    add(me);
    members.forEach((m) => add(m.login));
    people.forEach((n) => add(n.person));
    return list;
  }, [members, me, people]);
  const view = who !== "team" && chipPeople.includes(who) ? who : "team";
  const others = people.filter((n) => n.person !== me);
  const named = chipPeople.length > 0 || others.length > 0;

  function face(login: string) {
    return <Avatar key={login} login={login} url={members.find((m) => m.login === login)?.avatar_url} className="jv-face" />;
  }

  /** 状態の印（閉じたものは ✓） */
  function stateMark(n: number) {
    const issue = byNumber.get(n);
    if (!issue) return null;
    const { kind, status } = taskStatus(issue);
    return kind === "done" ? <span className="ok" title={status}>✓</span> : <span className={`jv-st k-${kind}`}>{status}</span>;
  }

  /** 明日の予定の札（押すとタスクの詳細。自分の札では × で外す） */
  function planChip(p: PlanItem, onRemove?: () => void) {
    const title = byNumber.get(p.number)?.title ?? p.title;
    return (
      <span key={p.number} className="jv-tchip" title={`#${p.number} ${title}`}>
        <button type="button" className="jv-tchip-open" onClick={() => onSelectIssue(p.number)}>
          {stateMark(p.number)}
          <span className="jv-no">#{p.number}</span>
          <span className="t">{title}</span>
        </button>
        {onRemove && (
          <button type="button" className="x" onClick={onRemove} title={tr("外す")} aria-label={tr("外す")}>
            ×
          </button>
        )}
      </span>
    );
  }

  function part(title: string, body: ReactNode) {
    return (
      <div className="jv-part">
        <span className="jv-part-t">{title}</span>
        {body}
      </div>
    );
  }

  /** 自分の札（ノートを書いて保存する） */
  function myCard(withName: boolean) {
    return (
      <div className="jv-card mine">
        {(withName || notesDirty) && (
          <div className="jv-card-head">
            {withName && face(me)}
            {withName && <span>{me}</span>}
            <span className="grow" />
            {notesDirty && (
              <button type="button" className="btn-primary jv-btn" onClick={handleSaveNotes} disabled={savingNotes}>
                {savingNotes ? tr("保存中...") : tr("保存")}
              </button>
            )}
          </div>
        )}
        {part(tr("ノート"), <textarea className="jv-ta" value={notesText} onChange={(e) => setDraft(e.target.value)} placeholder={tr("この日のメモを自由に記入...")} aria-label={tr("ノート")} />)}
        {part(
          tr("明日の予定"),
          <div ref={pickRef}>
            <div className="jv-tchips">
              {myPlan.map((p) => planChip(p, () => togglePlan(p)))}
              <button type="button" className="jv-tchip jv-add" aria-expanded={picking} onClick={() => setPicking((v) => !v)}>
                {tr("＋ タスクを選ぶ")}
              </button>
            </div>
            {picking && <PlanPicker issues={issues} me={me} members={members} plan={myPlan} onToggle={togglePlan} autoFocus={!narrow} />}
          </div>,
        )}
      </div>
    );
  }

  /** 読むだけの札（ほかの人のノート。日誌がまだない日の自分のノート） */
  function readCard(n: PersonNotes, withName: boolean) {
    const { note, plan } = parsePersonNotes(n.body);
    return (
      <div key={n.person} className="jv-card">
        {withName && (
          <div className="jv-card-head">
            {face(n.person)}
            <span>{n.person}</span>
          </div>
        )}
        {note && part(tr("ノート"), <Markdown text={note} onOpenIssue={onSelectIssue} className="jv-note-text" />)}
        {plan.length > 0 && part(tr("明日の予定"), <div className="jv-tchips">{plan.map((p) => planChip(p))}</div>)}
      </div>
    );
  }

  /** 終えたタスク・作ったメモの行（押すとタスクの詳細） */
  function rows(list: GitHubIssue[], mark: string) {
    if (list.length === 0) return <p className="jv-none">{tr("なし")}</p>;
    return list.map((i) => (
      <button key={i.number} type="button" className="jv-row" onClick={() => onSelectIssue(i.number)} title={`#${i.number} ${i.title}`}>
        <span className="ok" aria-hidden="true">{mark}</span>
        <span className="jv-no">#{i.number}</span>
        <span className="t">{i.title}</span>
      </button>
    ));
  }

  function renderMarkdown(md: string) {
    const lines = md.split("\n");
    const elements: ReactElement[] = [];

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];

      if (line.startsWith("## ")) {
        elements.push(
          <h3 key={i} className="jv-jsec">
            {line.substring(3)}
          </h3>
        );
        continue;
      }

      if (line.startsWith("- ")) {
        const text = line.substring(2);
        const parts = text.split(/(\[#\d+\])/g);
        elements.push(
          <div key={i} style={{ padding: "3px 0 3px 12px", fontSize: "var(--font-md)", color: "var(--text-secondary)" }}>
            <span style={{ color: "var(--text-faint)", marginRight: "6px" }}>-</span>
            {parts.map((part, j) => {
              if (/^\[#\d+\]$/.test(part)) {
                const num = parseInt(part.replace(/[^\d]/g, ""));
                return (
                  <span key={j} style={{ color: "var(--accent-blue)", fontWeight: 500, cursor: "pointer", textDecoration: "underline" }}
                    onClick={() => onSelectIssue(num)}>
                    {part}
                  </span>
                );
              }
              const labelMatch = part.match(/\(((?:セクション|分野):[^)]+)\)/);
              if (labelMatch) {
                const before = part.substring(0, part.indexOf("("));
                const label = labelMatch[1];
                return (
                  <span key={j}>
                    {before}
                    <span style={{
                      display: "inline-block", padding: "1px 6px", borderRadius: "10px",
                      fontSize: "var(--font-xs)", fontWeight: 600, backgroundColor: "var(--bg-tertiary)", color: "var(--text-muted)",
                    }}>
                      {label}
                    </span>
                  </span>
                );
              }
              return <span key={j}>{part}</span>;
            })}
          </div>
        );
        continue;
      }

      if (line.trim() === "") {
        elements.push(<div key={i} style={{ height: "4px" }} />);
        continue;
      }

      elements.push(
        <p key={i} style={{ fontSize: "var(--font-md)", color: "var(--text-secondary)", margin: "2px 0" }}>
          {line}
        </p>
      );
    }

    return elements;
  }

  // カレンダーの帯とマイルストーン（開いている・閉じた Issue の両方）
  const tasks = useMemo(() => calendarTasks([...issues, ...closedIssues], me), [issues, closedIssues, me]);
  const calMilestones = useMemo(() => calendarMilestones(milestones), [milestones]);

  // 選んだ日の予定: その日にかかっているタスク、その日が期限のマイルストーン（なければ次のマイルストーン）
  const dayTasks = tasks
    .filter((t) => t.start <= selectedDate && selectedDate <= t.end)
    .sort((a, b) => KIND_ORDER[a.kind] - KIND_ORDER[b.kind] || a.number - b.number);
  const dayMilestones = calMilestones.filter((m) => m.date === selectedDate);
  const nextMilestone = dayMilestones.length > 0 ? null : calMilestones.filter((m) => m.open && m.date > selectedDate).sort((a, b) => a.date.localeCompare(b.date))[0] ?? null;
  // 前に決めた予定（同じタスクは 1 行にまとめ、並べた人の顔を付ける）。カレンダーの帯と同じタスクも 1 行にする
  const plannedRows = useMemo(() => {
    const map = new Map<number, { number: number; title: string; people: string[] }>();
    for (const p of planned?.people ?? []) {
      for (const item of p.plan) {
        const row = map.get(item.number) ?? { number: item.number, title: item.title, people: [] };
        if (!row.people.includes(p.person)) row.people.push(p.person);
        map.set(item.number, row);
      }
    }
    return [...map.values()];
  }, [planned]);
  const bandTasks = dayTasks.filter((t) => !plannedRows.some((r) => r.number === t.number));
  const planCount = plannedRows.length + bandTasks.length + dayMilestones.length;

  /** 帯の期間（この日が期限・この日から・期間） */
  function whenOf(t: CalTask) {
    return t.end === selectedDate ? (
      <span className="jv-due">{tr("この日が期限")}</span>
    ) : (
      <span className="jv-when">{t.start === selectedDate ? tr("この日から（〜{md}）", { md: md(t.end) }) : `${md(t.start)}〜${md(t.end)}`}</span>
    );
  }

  const sel = fromYmd(selectedDate);
  const weekday = weekdayShort(sel);
  const isToday = selectedDate === today;

  const plans = (
    <div className="jv-sec">
      <h3 className="jv-sec-title">
        {trx("この日の予定 <0>{planCount} 件</0>", { planCount }, [<small />])}
      </h3>
      {plannedRows.map((r) => {
        const band = dayTasks.find((t) => t.number === r.number);
        return (
          <button
            key={`p${r.number}`}
            type="button"
            className="jv-plan jv-plan-mine"
            onClick={() => onSelectIssue(r.number)}
            title={tr("{md} に {who} が日誌の「明日の予定」に並べたタスク", { md: md(planned?.date ?? selectedDate), who: joinNames(r.people) })}
          >
            <span className="jv-plan-who">{r.people.map(face)}</span>
            {stateMark(r.number)}
            <span className="jv-plan-t">
              <span className="jv-no">#{r.number}</span> {byNumber.get(r.number)?.title ?? r.title}
            </span>
            {band && whenOf(band)}
          </button>
        );
      })}
      {bandTasks.map((t) => (
        <button key={t.number} type="button" className="jv-plan" onClick={() => onSelectIssue(t.number)} title={`#${t.number} ${t.title}`}>
          <span className={`jv-st k-${t.kind}`}>{t.status}</span>
          <span className="jv-plan-t">
            <span className="jv-no">#{t.number}</span> {t.title}
          </span>
          {whenOf(t)}
        </button>
      ))}
      {dayMilestones.map((m) => (
        <div key={m.number} className="jv-plan ms">
          {trx("<0>🎯</0><1>{title}</1><2>この日が期限</2>", { title: m.title }, [<span aria-hidden="true" />, <span className="jv-plan-t" />, <span className="jv-due" />])}
        </div>
      ))}
      {nextMilestone && (
        <div className="jv-plan ms next">
          <span aria-hidden="true">🎯</span>
          <span className="jv-plan-t">{nextMilestone.title}</span>
          <span className="jv-when">
            {trx("次の期限 {md}", { md: md(nextMilestone.date) })}
            {isToday ? tr("（あと {daysUntil} 日）", { daysUntil: daysUntil(nextMilestone.date) }) : ""}
          </span>
        </div>
      )}
      {planCount === 0 && !nextMilestone && <p className="jv-none">{tr("この日の予定はありません")}</p>}
    </div>
  );

  // 自分の札（日誌がまだない日も書ける。保存するときに日誌を作る）
  const myPart = (withName: boolean) => myCard(withName);

  // チーム全体: 自分の札、ほかの人の札、1.1 より前のノート、日誌の残りの節（完了・メモ・統計）
  const teamBody = (
    <>
      {myPart(named)}
      {others.map((n) => readCard(n, named))}
      {journalContent ? (
        <>
          {legacyNote && (
            <div className="jv-card jv-card-old">
              <div className="jv-card-head">
                <span title={tr("1.1 より前に、チームで 1 つのノートとして書いたもの")}>{tr("チーム")}</span>
              </div>
              <Markdown text={legacyNote} onOpenIssue={onSelectIssue} className="jv-note-text" />
            </div>
          )}
          {renderMarkdown(stripNotesSection(journalContent).split("\n").filter((l) => !l.startsWith("# ")).join("\n"))}
        </>
      ) : (
        <p className="jv-none">{tr("この日の日誌はまだありません")}</p>
      )}
    </>
  );

  // 1 人の日誌: その人のノートと、その日に終えたタスク・作ったメモ
  const personBody = (() => {
    if (view === "team") return null;
    const theirs = people.find((n) => n.person === view);
    const day = memberDay(issues, closedIssues, view, selectedDate);
    return (
      <>
        {view === me ? myPart(false) : theirs ? readCard(theirs, false) : null}
        {view !== me && !theirs && <p className="jv-none">{tr("この日のノートはありません")}</p>}
        <h3 className="jv-jsec">{trx("完了 <0>{n}</0>", { n: day.done.length }, [<small />])}</h3>
        {rows(day.done, "✓")}
        <h3 className="jv-jsec">{trx("メモ <0>{n}</0>", { n: day.memos.length }, [<small />])}</h3>
        {rows(day.memos, "📝")}
      </>
    );
  })();

  const journal = (
    <div className="jv-sec">
      <h3 className="jv-sec-title">
        {tr("📓 日誌")}
        <span className="grow" />
        {view === "team" && share && journalContent && !loading && (
          <JournalShare date={selectedDate} journal={withPlan(withNotes(journalContent, notesText), myPlan)} user={me} {...share} />
        )}
        {view === "team" && (
          <button type="button" className="btn-primary jv-btn" onClick={handleGenerate} disabled={generating || loading}>
            {generating ? tr("作っています…") : journalContent ? tr("更新") : tr("日誌を作る")}
          </button>
        )}
      </h3>
      {chipPeople.length > 0 && (
        <div className="jv-whos" role="tablist" aria-label={tr("だれの日誌か")}>
          <button type="button" role="tab" aria-selected={view === "team"} className={`jv-who${view === "team" ? " on" : ""}`} onClick={() => setWho("team")} title={tr("チーム全体の日誌")}>
            {tr("チーム")}
          </button>
          {chipPeople.map((login) => (
            <button key={login} type="button" role="tab" aria-selected={view === login} className={`jv-who${view === login ? " on" : ""}`} onClick={() => setWho(login)} title={tr("{login} の日誌", { login })}>
              {face(login)}
              {login}
            </button>
          ))}
        </div>
      )}
      {loading ? <div className="empty-message">{tr("読み込み中...")}</div> : view === "team" ? teamBody : personBody}
    </div>
  );

  const calendar = (
    <section className="form-card jv-cal">
      <JournalCalendar
        month={month}
        selected={selectedDate}
        today={today}
        journals={journalDates}
        tasks={tasks}
        milestones={calMilestones}
        compact={narrow}
        onSelect={selectDate}
        onMonth={moveMonth}
        onToday={() => selectDate(today)}
        onOpenIssue={onSelectIssue}
      />
    </section>
  );

  const dayHead = (
    <div className="jv-day-head">
      <h2>
        {tr("{m} 月 {d} 日（{w}）", { m: sel.getMonth() + 1, d: sel.getDate(), w: weekday })}
      </h2>
      {isToday && <span className="jv-today">{tr("今日")}</span>}
      <span className="grow" />
      <button type="button" className="btn-sm" onClick={() => moveDay(-1)} aria-label={tr("前の日")}>◀</button>
      <button type="button" className="btn-sm" onClick={() => moveDay(1)} aria-label={tr("次の日")}>▶</button>
    </div>
  );
  const dayLabel = tr("{v}月{getDate}日", { v: sel.getMonth() + 1, getDate: sel.getDate() });

  // スマホ・せまい窓: カレンダーの下に、その日（予定と日誌）を縦に並べる。中くらいの窓: カレンダーの右に、その日（予定と日誌）
  if (narrow || !roomy) {
    return (
      <div className={`content journal-view${narrow ? " narrow" : ""}`}>
        {calendar}
        <section className="form-card jv-day" aria-label={dayLabel}>
          {dayHead}
          {plans}
          {journal}
        </section>
      </div>
    );
  }

  // 広い窓: 左にカレンダーとその日の予定、右に日誌
  return (
    <div className="content journal-view jv2">
      <div className="jv2-left">
        {calendar}
        <section className="form-card jv2-plans" aria-label={dayLabel}>
          {plans}
        </section>
      </div>
      <section className="form-card jv-day" aria-label={dayLabel}>
        {dayHead}
        {journal}
      </section>
    </div>
  );
}
