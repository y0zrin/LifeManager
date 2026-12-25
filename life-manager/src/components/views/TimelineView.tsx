import { useState, useEffect, useCallback, useMemo, useRef, type ReactNode } from "react";
import type { GitHubIssue, GitHubMilestone, GitHubUser } from "../../lib/types";
import { daysUntil } from "../../lib/due";
import { JournalCalendar, calendarMilestones, calendarTasks, fromYmd, md, taskStatus, ymd, type CalTask } from "./JournalCalendar";
import { monthLong, tr, trx, weekdayShort } from "../../lib/i18n";
import { personJournal } from "../../lib/dailyReport";
import { JournalShare, type JournalShareActions } from "./JournalShare";
import { Avatar } from "../common/Avatar";
import { Markdown } from "../common/Markdown";
import { buildPersonNotes, latestPlans, parsePersonNotes, planDays, type JournalDay, type LatestPlans, type PersonNotes, type PlanItem } from "../../lib/journalNotes";
import { closedAs, inProgressCount, memberDay } from "../../lib/journalMembers";
import { useDismiss } from "../../hooks/useDismiss";
import { PlanPicker } from "./PlanPicker";
import { usePhone } from "../../hooks/usePhone";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "../phone/PhoneBar";
import { PhoneWeek } from "../phone/PhoneWeek";
import { PhoneWriteBar } from "../phone/PhoneWriteBar";
import { nick, nickFull } from "../../lib/nickname";

interface TimelineViewProps {
  issues: GitHubIssue[];
  closedIssues: GitHubIssue[];
  milestones: GitHubMilestone[];
  /** ログインしている人（自分の担当の帯に、ふちをつける。自分のノートの札を見分ける） */
  me: string;
  /** 札に出す人（GitHub のコラボレーター。ローカルのプロジェクトは空。4-43 #340） */
  members: GitHubUser[];
  /** ローカルのプロジェクト（使う人が 1 人なので、終えたタスクとメモを人で絞らない。4-45 #345） */
  local: boolean;
  /** GitHub へ移して、読むだけになったローカルのプロジェクト（ノートは表示だけにする。7-29） */
  readOnly?: boolean;
  /** 日誌を書いた日と人（📓） */
  onListJournalDays: () => Promise<JournalDay[]>;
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

/** スマホの下の段に、顔を並べて切り替える人数（多い時・幅がせまい時は、パネルで選ぶ） */
const FACES = 3;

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
 * 日誌は人ごと（4-45 #345）。ノートと明日の予定は、人のファイル（journal/日付/ログイン名.md）に、自分の札で書いて保存する。
 * その日に終えたタスクと作ったメモは、タスクから数える。上の札で、メンバーの日誌に切り替える（4-43 #340）。
 * 自分の札で「明日の予定」にタスクを並べると、次の日（7 日先まで）の「この日の予定」の先頭に出る（タスクの日程や担当は変えない）
 */
export function TimelineView({ issues, closedIssues, milestones, me, members, local, readOnly = false, onListJournalDays, onGetNotes, onSaveNotes, onSelectIssue, share }: TimelineViewProps) {
  const [selectedDate, setSelectedDate] = useState(ymd(new Date()));
  const [month, setMonth] = useState(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), 1);
  });
  /** 日誌を書いた日と人（日付 → 人） */
  const [days, setDays] = useState<Map<string, Set<string>>>(new Map());
  const [loading, setLoading] = useState(false);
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
  /** 見ている日誌の人（null は自分） */
  const [who, setWho] = useState<string | null>(null);
  /** 読んだ日の、人のノート（前に決めた予定を探すときに読み直さない） */
  const notesCache = useRef(new Map<string, PersonNotes[]>());
  const pickRef = useRef<HTMLDivElement>(null);
  const closePicker = useCallback(() => setPicking(false), []);
  useDismiss(pickRef, picking, closePicker);
  const narrow = useNarrow();
  // 2 列（左にカレンダーと予定、右に日誌）にするのは、日誌の列に幅がとれる窓のとき
  const roomy = useNarrow("(min-width: 1180px)");
  // スマホの画面（1.1.1）: 上は見るだけ、ノートを先に、日・月・人の切り替えは下の段
  const phone = usePhone();
  const facesFit = useNarrow("(min-width: 430px)");
  const [sheet, setSheet] = useState<"month" | "who" | "plan" | null>(null);
  const [writing, setWriting] = useState(false);
  const noteRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!writing) return;
    // キーボードが出てから、ノートを上の端へ寄せる
    const t = window.setTimeout(() => noteRef.current?.scrollIntoView({ block: "start" }), 350);
    return () => window.clearTimeout(t);
  }, [writing]);
  const today = ymd(new Date());

  // 親が描き直すたびに関数が作り直されても読み直さないよう、最新の関数を覚えておく（書きかけのノートが消えないように）
  const listDaysRef = useRef(onListJournalDays);
  listDaysRef.current = onListJournalDays;
  const getNotesRef = useRef(onGetNotes);
  getNotesRef.current = onGetNotes;
  /** 今出している日（読み終わる前に日を変えたら、前の日の結果は捨てる） */
  const shownDate = useRef(selectedDate);

  // 日誌を書いた日と人（📓）
  useEffect(() => {
    let alive = true;
    void listDaysRef.current().then((list) => {
      if (!alive) return;
      const map = new Map<string, Set<string>>();
      for (const d of list) map.set(d.date, (map.get(d.date) ?? new Set<string>()).add(d.person));
      setDays(map);
    });
    return () => {
      alive = false;
    };
  }, []);

  /** その人がその日に日誌を書いた・消した（📓 に入れる・外す） */
  const markDay = useCallback((date: string, person: string, written: boolean) => {
    setDays((prev) => {
      if ((prev.get(date)?.has(person) ?? false) === written) return prev;
      const next = new Map(prev);
      const set = new Set(next.get(date));
      if (written) set.add(person);
      else set.delete(person);
      if (set.size > 0) next.set(date, set);
      else next.delete(date);
      return next;
    });
  }, []);

  const fetchJournal = useCallback(async (date: string) => {
    shownDate.current = date;
    setLoading(true);
    const notes = await getNotesRef.current(date).catch((): PersonNotes[] => []);
    notesCache.current.set(date, notes);
    if (shownDate.current !== date) return;
    setPeople(notes);
    setDraft(null);
    setPlanDraft(null);
    setPicking(false);
    // 日の一覧が古くても、読めたノートの人は 📓 に入れる
    notes.forEach((n) => markDay(date, n.person, true));
    setLoading(false);
  }, [markDay]);

  useEffect(() => {
    fetchJournal(selectedDate);
  }, [selectedDate, fetchJournal]);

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

  async function handleSaveNotes() {
    const text = notesText;
    const planNow = planDraft;
    const date = selectedDate;
    setSavingNotes(true);
    try {
      const saved = await onSaveNotes(date, buildPersonNotes(text, myPlan));
      if (me) {
        notesCache.current.set(date, putPerson(notesCache.current.get(date) ?? people, me, saved));
        markDay(date, me, saved !== "");
      }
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
  // 札の人: 自分を先頭に、メンバー、その日にノートを書いた人（2 人以上のときだけ札を出す）
  const chipPeople = useMemo(() => {
    const list: string[] = [];
    const add = (login: string) => {
      if (login && !list.includes(login)) list.push(login);
    };
    add(me);
    members.forEach((m) => add(m.login));
    people.forEach((n) => add(n.person));
    return list;
  }, [members, me, people]);
  const view = who !== null && chipPeople.includes(who) ? who : me;
  /** 見ている人が日誌を書いた日（📓） */
  const viewDates = useMemo(() => new Set([...days].filter(([, people]) => people.has(view)).map(([date]) => date)), [days, view]);

  // 前に決めた予定: 前の 7 日のうち、見ている人が日誌を書いた日を、新しい順に、その人の予定が見つかるまで読む
  useEffect(() => {
    let alive = true;
    setPlanned(null);
    const theirs = (day: string) => notesCache.current.get(day)?.filter((n) => n.person === view);
    void (async () => {
      for (const day of planDays(selectedDate)) {
        if (!notesCache.current.has(day)) {
          if (!days.get(day)?.has(view)) continue;
          const list = await getNotesRef.current(day).catch((): PersonNotes[] => []);
          if (!alive) return;
          notesCache.current.set(day, list);
        }
        if (theirs(day)?.some((n) => parsePersonNotes(n.body).plan.length > 0)) break;
      }
      if (alive) setPlanned(latestPlans(selectedDate, theirs));
    })();
    return () => {
      alive = false;
    };
  }, [selectedDate, days, view]);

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
  function myCard() {
    return (
      <div className="jv-card mine">
        {notesDirty && (
          <div className="jv-card-head">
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

  /** 読むだけの札（ほかの人のノート） */
  function readCard(n: PersonNotes) {
    const { note, plan } = parsePersonNotes(n.body);
    return (
      <div key={n.person} className="jv-card">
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
        {i.state === "closed" && closedAs(i) && <span className="jv-st k-todo">{tr(closedAs(i))}</span>}
      </button>
    ));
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
  // 前に決めた予定（見ている人の分）。カレンダーの帯と同じタスクも 1 行にする
  const plannedRows = useMemo(() => {
    const rows: PlanItem[] = [];
    for (const p of planned?.people ?? []) {
      for (const item of p.plan) if (!rows.some((r) => r.number === item.number)) rows.push(item);
    }
    return rows;
  }, [planned]);
  const bandTasks = dayTasks.filter((t) => !plannedRows.some((r) => r.number === t.number));
  const planCount = plannedRows.length + bandTasks.length + dayMilestones.length;

  /** 帯の期間（この日が期限・この日から・期間） */
  const whenText = (t: CalTask) =>
    t.end === selectedDate ? tr("この日が期限") : t.start === selectedDate ? tr("この日から（〜{md}）", { md: md(t.end) }) : `${md(t.start)}〜${md(t.end)}`;
  function whenOf(t: CalTask) {
    return <span className={t.end === selectedDate ? "jv-due" : "jv-when"}>{whenText(t)}</span>;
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
            title={tr("{md} の日誌の「明日の予定」に並べたタスク", { md: md(planned?.date ?? selectedDate) })}
          >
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

  // 見ている人の日誌: ノートと明日の予定、その日に終えたタスク・作ったメモ
  const theirs = people.find((n) => n.person === view);
  const day = memberDay(issues, closedIssues, local ? null : view, selectedDate);
  const body = (
    <>
      {view === me && !readOnly ? myCard() : theirs ? readCard(theirs) : <p className="jv-none">{tr("この日のノートはありません")}</p>}
      <h3 className="jv-jsec">{trx("完了 <0>{n}</0>", { n: day.done.length }, [<small />])}</h3>
      {rows(day.done, "✓")}
      <h3 className="jv-jsec">{trx("メモ <0>{n}</0>", { n: day.memos.length }, [<small />])}</h3>
      {rows(day.memos, "📝")}
    </>
  );
  // 日報を送る・ファイルで出すのは、自分の日誌に何か書いてあるとき
  const hasMine = view === me && (notesText.trim() !== "" || myPlan.length > 0 || day.done.length > 0 || day.memos.length > 0);

  const shareRow = share && hasMine && !loading && (
    <JournalShare
      date={selectedDate}
      journal={personJournal({ date: selectedDate, user: me, notes: notesText, plan: myPlan, done: day.done, memos: day.memos, inProgress: inProgressCount(issues, local ? null : me) })}
      user={me}
      {...share}
    />
  );

  const journal = (
    <div className="jv-sec">
      <h3 className="jv-sec-title">
        {tr("📓 日誌")}
        <span className="grow" />
        {shareRow}
      </h3>
      {chipPeople.length > 1 && (
        <div className="jv-whos" role="tablist" aria-label={tr("だれの日誌か")}>
          {chipPeople.map((login) => (
            <button key={login} type="button" role="tab" aria-selected={view === login} className={`jv-who${view === login ? " on" : ""}`} onClick={() => setWho(login)} title={tr("{login} の日誌", { login: nickFull(login) })}>
              {face(login)}
              {nick(login)}
            </button>
          ))}
        </div>
      )}
      {loading ? <div className="empty-message">{tr("読み込み中...")}</div> : body}
    </div>
  );

  const monthGrid = (onSelect: (date: string) => void) => (
    <JournalCalendar
      month={month}
      selected={selectedDate}
      today={today}
      journals={viewDates}
      tasks={tasks}
      milestones={calMilestones}
      compact={narrow}
      onSelect={onSelect}
      onMonth={moveMonth}
      onToday={() => onSelect(today)}
      onOpenIssue={onSelectIssue}
    />
  );
  const calendar = <section className="form-card jv-cal">{monthGrid(selectDate)}</section>;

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

  if (phone) {
    const editing = view === me && !readOnly;
    const theirNote = theirs ? parsePersonNotes(theirs.body) : null;
    const plan = editing ? myPlan : theirNote?.plan ?? [];
    const statusOf = (n: number) => {
      const issue = byNumber.get(n);
      return issue ? taskStatus(issue).status : "";
    };
    const li = (key: string, icon: string, n: number, title: string, sub: string, onRemove?: () => void) => (
      <div key={key} className="ph-li">
        <span className="ph-li-icon" aria-hidden="true">{icon}</span>
        <button type="button" className="ph-li-main" onClick={() => onSelectIssue(n)}>
          <span className="ph-clamp">{byNumber.get(n)?.title ?? title}</span>
          <span className="ph-sub">{[`#${n}`, sub].filter(Boolean).join("　")}</span>
        </button>
        {onRemove && <button type="button" className="ph-li-x" aria-label={tr("外す")} onClick={onRemove}>×</button>}
      </div>
    );
    const section = (title: string, n: number, list: ReactNode) => n > 0 && (
      <div className="ph-panel">
        <h3 className="ph-title">{title}<span className="ph-title-n">{n}</span></h3>
        {list}
      </div>
    );
    const iconOf = (n: number) => (byNumber.get(n)?.state === "closed" ? "✓" : "📌");
    const saveBtn = (
      <PhoneBtn size="wide" className="go" disabled={savingNotes || !notesDirty} onMouseDown={(e) => e.preventDefault()} onClick={() => { (document.activeElement as HTMLElement | null)?.blur(); void handleSaveNotes(); }}>
        {savingNotes ? tr("保存中...") : tr("保存")}
      </PhoneBtn>
    );
    const pickDay = (date: string) => {
      setSheet(null);
      selectDate(date);
      window.scrollTo(0, 0);
    };
    return (
      <div className="content phone-page jp">
        <div className="ph-panel ph-top">
          <span className="ph-top-line jp-date">
            <b>{tr("{m} 月 {d} 日（{w}）", { m: sel.getMonth() + 1, d: sel.getDate(), w: weekday })}</b>
            {isToday && <span className="jv-today">{tr("今日")}</span>}
            {chipPeople.length > 1 && <span className="ph-top-right">{view}</span>}
          </span>
          <span><b>{planCount}</b> {tr("予定")}</span>
          <span><b>{day.done.length}</b> {tr("完了")}</span>
          <span><b>{day.memos.length}</b> {tr("メモ")}</span>
          {nextMilestone && (
            <span className="jp-ms"><span>🎯 {nextMilestone.title}</span>{isToday ? tr("あと {days} 日", { days: daysUntil(nextMilestone.date) }) : `〜${md(nextMilestone.date)}`}</span>
          )}
          {dayMilestones.map((m) => <span key={m.number} className="jp-ms"><span>🎯 {m.title}</span>{tr("この日が期限")}</span>)}
        </div>

        <div className="ph-panel" ref={noteRef}>
          <h3 className="ph-title">{tr("ノート")}</h3>
          {loading ? (
            <p className="ph-empty">{tr("読み込み中...")}</p>
          ) : editing ? (
            <textarea className="jp-ta" value={notesText} aria-label={tr("ノート")} onChange={(e) => setDraft(e.target.value)} onFocus={() => setWriting(true)} onBlur={() => setWriting(false)} />
          ) : theirNote?.note ? (
            <Markdown text={theirNote.note} onOpenIssue={onSelectIssue} className="jv-note-text jp-note" />
          ) : (
            <p className="ph-empty">{tr("この日のノートはありません")}</p>
          )}
          {!loading && (editing || plan.length > 0) && (
            <>
              <h3 className="ph-title jp-plan">{tr("明日の予定")}</h3>
              {plan.map((p) => li(`t${p.number}`, iconOf(p.number), p.number, p.title, statusOf(p.number), editing ? () => togglePlan(p) : undefined))}
              {editing && (
                <div className="ph-li">
                  <span className="ph-li-icon" aria-hidden="true">＋</span>
                  <button type="button" className="ph-li-main" onClick={() => setSheet("plan")}>{tr("タスクを選ぶ")}</button>
                </div>
              )}
            </>
          )}
        </div>

        {section(tr("この日の予定"), plannedRows.length + bandTasks.length, (
          <>
            {plannedRows.map((r) => {
              const band = dayTasks.find((t) => t.number === r.number);
              return li(`p${r.number}`, iconOf(r.number), r.number, r.title, [statusOf(r.number), band ? whenText(band) : ""].filter(Boolean).join(tr("・")));
            })}
            {bandTasks.map((t) => li(`b${t.number}`, t.kind === "done" ? "✓" : "🗓", t.number, t.title, `${t.status}${tr("・")}${whenText(t)}`))}
          </>
        ))}
        {section(tr("完了"), day.done.length, day.done.map((i) => li(`d${i.number}`, "✓", i.number, i.title, closedAs(i) ? tr(closedAs(i)) : "")))}
        {section(tr("メモ"), day.memos.length, day.memos.map((i) => li(`m${i.number}`, "📝", i.number, i.title, "")))}
        {shareRow && <div className="ph-panel">{shareRow}</div>}

        {writing ? (
          <PhoneWriteBar><PhoneRow>{saveBtn}</PhoneRow></PhoneWriteBar>
        ) : (
          <PhoneBar>
            {notesDirty ? (
              <PhoneRow memo>{saveBtn}</PhoneRow>
            ) : (
              <>
                <PhoneWeek selected={selectedDate} today={today} journals={viewDates} milestones={new Set(calMilestones.map((m) => m.date))} onSelect={pickDay} />
                <PhoneRow memo>
                  <PhoneBtn size="icon" aria-label={tr("前の週")} onClick={() => moveDay(-7)}>‹</PhoneBtn>
                  <PhoneBtn size="wide" aria-label={tr("月のカレンダー")} onClick={() => setSheet("month")}>{monthLong(sel.getMonth() + 1)} <span aria-hidden="true">▴</span></PhoneBtn>
                  <PhoneBtn size="icon" aria-label={tr("次の週")} onClick={() => moveDay(7)}>›</PhoneBtn>
                  {chipPeople.length > 1 && (chipPeople.length <= FACES && facesFit ? (
                    <PhoneSeg label={tr("だれの日誌か")} value={view} onChange={setWho} items={chipPeople.map((login) => ({ key: login, label: face(login), name: nick(login) }))} />
                  ) : (
                    <PhoneBtn size="icon" aria-label={tr("だれの日誌か")} onClick={() => setSheet("who")}>{face(view)}</PhoneBtn>
                  ))}
                </PhoneRow>
              </>
            )}
          </PhoneBar>
        )}

        <MobileSheet open={sheet === "month"} title={tr("月のカレンダー")} onClose={() => setSheet(null)}>
          {monthGrid(pickDay)}
        </MobileSheet>
        <MobileSheet open={sheet === "who"} title={tr("だれの日誌か")} onClose={() => setSheet(null)}>
          {chipPeople.map((login) => <SheetOption key={login} icon={face(login)} on={login === view} onClick={() => { setSheet(null); setWho(login); }}>{nick(login)}</SheetOption>)}
        </MobileSheet>
        <MobileSheet open={sheet === "plan"} title={tr("明日の予定")} onClose={() => setSheet(null)} footer={<button type="button" className="m-go" onClick={() => setSheet(null)}>{tr("決める")}</button>}>
          <PlanPicker issues={issues} me={me} members={members} plan={myPlan} onToggle={togglePlan} autoFocus={false} />
        </MobileSheet>
      </div>
    );
  }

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
