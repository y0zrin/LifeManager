import { labelInk } from "../../lib/labelInk";
import { Fragment, useState, useRef, useEffect, useMemo, useContext, useCallback, type ReactNode } from "react";
import type { BoardColumn, GitHubIssue, GitHubLabel, GitHubMilestone, GitHubUser, WriteFailure } from "../../lib/types";
import { IssueCard } from "../common/IssueCard";
import { IssueTable } from "../common/IssueTable";
import { TaskFilterButton, TaskFilterChips, TaskFilterGroups, clearAll, filterCount, filterTexts, type TaskFilterProps } from "../common/TaskFilterButton";
import { MobileSheet, SheetRow } from "../common/MobileSheet";
import { isMobile } from "../../lib/platform";
import { usePhone } from "../../hooks/usePhone";
import { PhoneCard } from "../phone/PhoneCard";
import { PhoneTaskBar } from "../phone/PhoneTaskBar";
import { PhoneListTop } from "../phone/PhoneStats";
import type { TaskDraft } from "../../lib/create";
import { snack } from "../../lib/snack";
import { SavedViewsMenu } from "../common/SavedViewsMenu";
import { EstimatePicker, EstimateSumText, estimateTotalText, useEstimateUnit } from "../common/EstimateChip";
import { BulkBar, type BulkAction } from "../common/BulkBar";
import { IssueIndexContext } from "../common/SubIssueMarks";
import { TemplatePicker } from "../common/TemplatePicker";
import { CreateForm, FieldRow, LabelRows, PickChip } from "../common/CreateForm";
import { BUILTIN_TEMPLATES, newIssueLabels, type IssueTemplate } from "../../lib/issueTemplates";
import { serializeGanttDates, withGanttDates } from "../../lib/ganttParser";
import { localToday, plansFor, type TentativePlan } from "../../lib/ganttSchedule";
import { isSending, issueRef } from "../../lib/issueRef";
import { isEscape } from "../../lib/keys";
import { stepDirection, withTransition } from "../../lib/motion";
import { celebrateDone, sparkleNew } from "../../lib/celebrate";
import { isSameRepo, parseIssueApiUrl } from "../../lib/subIssues";
import { ME, type MilestoneFilter, type SavedView, type StateFilter, type ViewSettings } from "../../lib/savedViews";
import { ESTIMATE_PREFIX, estimateOf, parseEstimateLabel, sumEstimates, withEstimate } from "../../lib/estimate";
import {
  GROUP_LABELS, groupIssues, matchesLabelFilters, sortIssues, SORT_LABELS,
  type GroupKey, type LabelFilters, type ListMode, type SortKey,
} from "../../lib/taskList";
import { Avatar } from "../common/Avatar";
import { groupHeading, inCategory, SECTION_PREFIX } from "../../lib/section";
import { addedCategories } from "../../lib/labelCategory";
import { labelText, tr, trx } from "../../lib/i18n";
import { isLoadError } from "../../lib/statusLine";
import { followMeAssignees } from "../../lib/project";
import { followAssignee, rememberAssignee, startAssignee } from "../../lib/assigneeMemory";
import { searchKey } from "../../lib/searchKey";
import { nick } from "../../lib/nickname";

/** 並び・まとめ方・カード／表は、次に開いたときも同じにする */
const SORT_STORE = "task-list-sort";
const GROUP_STORE = "task-list-group";
const MODE_STORE = "task-list-mode";
/** 前の版の「親子でまとめる」（まとめ方がまだ無いときに読む） */
const TREE_STORE = "task-list-tree";

function loadSort(): SortKey {
  try {
    const v = localStorage.getItem(SORT_STORE);
    return v && v in SORT_LABELS ? (v as SortKey) : "new";
  } catch {
    return "new";
  }
}

function loadGroup(): GroupKey {
  try {
    const v = localStorage.getItem(GROUP_STORE);
    if (v && v in GROUP_LABELS) return v as GroupKey;
    return localStorage.getItem(TREE_STORE) === "off" ? "none" : "tree";
  } catch {
    return "tree";
  }
}

function loadMode(): ListMode {
  try {
    return localStorage.getItem(MODE_STORE) === "table" ? "table" : "card";
  } catch {
    return "card";
  }
}

function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // 覚えられなくても、今の画面では使える
  }
}

type IssueUpdates = { title?: string; body?: string; labels?: string[]; assignees?: string[]; milestone?: number | null };

/** まとめて変えたあとの知らせ */
function bulkMessage(action: BulkAction, n: number): string {
  switch (action.kind) {
    case "close":
      return tr("{n} 件を完了にしました", { n });
    case "reopen":
      return tr("{n} 件を再開しました", { n });
    case "status":
      return tr("{n} 件の状態を「{replace}」にしました", { n, replace: tr(action.label.replace("状態:", "")) });
    case "label":
      return tr("{n} 件にラベル「{label}」を付けました", { n, label: action.label });
    case "milestone":
      return action.number === null ? tr("{n} 件のマイルストーンを外しました", { n }) : tr("{n} 件のマイルストーンを「{title}」にしました", { n, title: action.title });
    case "assignee":
      return action.login === null ? tr("{n} 件の担当を外しました", { n }) : tr("{n} 件の担当を「{login}」にしました", { n, login: nick(action.login) });
    case "estimate":
      return action.value === null ? tr("{n} 件の見積もりを外しました", { n }) : tr("{n} 件の見積もりを「{value}」にしました", { n, value: action.value });
    case "schedule":
      return tr("{n} 件の日程を、見積もりから決めました", { n });
  }
}

interface DashboardViewProps {
  /** 今のプロジェクト（owner/repo。選んだ担当者を、プロジェクトごとに覚える） */
  project: string;
  /** この人の担当で開く（オーバービューのメンバーの今から。#246）。使ったら onAssigneeRequestHandled */
  assigneeRequest?: { login: string; at: number } | null;
  onAssigneeRequestHandled?: () => void;
  issues: GitHubIssue[];
  closedIssues: GitHubIssue[];
  labels: GitHubLabel[];
  milestones: GitHubMilestone[];
  collaborators: GitHubUser[];
  currentUser: string;
  filters: LabelFilters;
  onFiltersChange: (filters: LabelFilters) => void;
  onClose: (n: number) => Promise<WriteFailure>;
  onReopen: (n: number, undo?: boolean) => Promise<WriteFailure>;
  onPromote: (n: number) => void;
  onStatusChange: (n: number, status: string) => Promise<WriteFailure>;
  /** ラベル・マイルストーン・担当をまとめて変えるときに使う */
  onUpdateIssue: (n: number, updates: IssueUpdates) => Promise<WriteFailure>;
  /** Issue テンプレート（.github/ISSUE_TEMPLATE）を読む・置く */
  onListTemplates: () => Promise<IssueTemplate[]>;
  onAddTemplates: (templates: IssueTemplate[]) => Promise<IssueTemplate[]>;
  onCreateIssue: (
    title: string, body: string, labels: string[], milestone: number | null, assignees?: string[],
    extra?: { prepare?: () => Promise<void>; onCreated?: (n: number) => Promise<void> | void },
  ) => Promise<number>;
  onRefresh: () => Promise<void>;
  onSelectIssue: (n: number) => void;
  onAddReminder: (issueNumber: number, title: string, datetime: string, channels: string[]) => Promise<void>;
  /** 保存した見方（config/views.yaml。チームで共有する） */
  savedViews: SavedView[];
  onSaveViews: (views: SavedView[]) => Promise<void>;
  /** 「状態」でまとめるときの順番（ボードの列の順） */
  stateOrder: string[];
  /** ボードの区画（スマホのカードの、状態の札とパネル） */
  columns: BoardColumn[];
  /** スマホ: 番号で開く（一覧にないタスク・プルリクも） */
  onOpenNumber: (n: number) => void;
  /** スマホ: 作るパネルの「くわしく」で渡された中身。使ったら onDraftHandled */
  draft?: TaskDraft | null;
  onDraftHandled?: () => void;
  /** 見積もりのラベルがなければ作る（色をそろえるため） */
  onEnsureEstimateLabel: (value: number) => Promise<void>;
  status?: string;
  /** 左に一覧・右に詳細に分けられる（PC で、窓が広いとき）。分けるのはカードのときだけ */
  splitCapable?: boolean;
  /** 左右に分けているか（分けているあいだは、選んだタスクを右に出す） */
  onSplitChange?: (active: boolean) => void;
  /** 右に出しているタスク */
  selectedIssue?: number | null;
  /** 右の欄に出すもの（選んだタスクの詳細） */
  detail?: ReactNode;
}

/** 左の一覧の幅（%）。ドラッグで変えて、覚える */
const SPLIT_STORE = "task-split-left";
const SPLIT_MIN = 26;
const SPLIT_MAX = 66;
const clampSplit = (v: number) => Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, v));

function loadSplit(): number {
  try {
    const v = Number(localStorage.getItem(SPLIT_STORE));
    return v ? clampSplit(v) : 40;
  } catch {
    return 40;
  }
}

export function DashboardView({
  project, issues, closedIssues, labels, milestones, collaborators, currentUser, filters, onFiltersChange,
  onClose, onReopen, onPromote, onStatusChange, onUpdateIssue, onListTemplates, onAddTemplates,
  onCreateIssue, onRefresh, onSelectIssue, onAddReminder, savedViews, onSaveViews, stateOrder, onEnsureEstimateLabel, status,
  splitCapable = false, onSplitChange, selectedIssue = null, detail, assigneeRequest = null, onAssigneeRequestHandled,
  columns, onOpenNumber, draft = null, onDraftHandled,
}: DashboardViewProps) {
  const phone = usePhone();
  const index = useContext(IssueIndexContext);
  const unit = useEstimateUnit();
  const [showIssueForm, setShowIssueForm] = useState(false);
  const [issueTitle, setIssueTitle] = useState("");
  const [issueBody, setIssueBody] = useState("");
  const [issueSelectedLabels, setIssueSelectedLabels] = useState<string[]>(newIssueLabels);
  const [issueMilestone, setIssueMilestone] = useState<number | undefined>(undefined);
  const [issueAssignees, setIssueAssignees] = useState<string[]>(currentUser ? [currentUser] : []);
  const [issueReminderDatetime, setIssueReminderDatetime] = useState("");
  const [issueReminderChannels, setIssueReminderChannels] = useState<string[]>(["os"]);
  const [reminderOpen, setReminderOpen] = useState(false);
  const [issueGanttStart, setIssueGanttStart] = useState("");
  const [issueGanttEnd, setIssueGanttEnd] = useState("");
  const bodyRef = useRef<HTMLTextAreaElement>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [showSuggestions, setShowSuggestions] = useState(false);

  const suggestions = useMemo(() => {
    if (issueTitle.length < 2) return [];
    const q = searchKey(issueTitle);
    return [...issues, ...closedIssues]
      .filter(i => !isSending(i.number) && searchKey(i.title).includes(q))
      .slice(0, 5);
  }, [issueTitle, issues, closedIssues]);

  // プロジェクト切替時にマイルストーン選択をリセット
  useEffect(() => {
    setIssueMilestone(undefined);
  }, [milestones]);
  const [assigneeFilter, setAssigneeFilter] = useState(() => startAssignee(project, currentUser || ""));
  // 自分で選んだときは覚えて、ほかの画面から戻ったときもそのままにする（7-24）
  const chooseAssignee = (login: string) => {
    rememberAssignee(project, login, currentUser || "");
    setAssigneeFilter(login);
  };
  // 自分の名前が変わったら（プロジェクトを切り替えた・名前を読み終えた）、前の自分を指していた絞り込みと作る欄の担当を、今の自分にする（6-3 #357）
  const meBefore = useRef(currentUser);
  useEffect(() => {
    const before = meBefore.current;
    meBefore.current = currentUser;
    if (before === currentUser) return;
    setAssigneeFilter((f) => followAssignee(project, f, before || "", currentUser || ""));
    setIssueAssignees((a) => followMeAssignees(a, before, currentUser));
  }, [currentUser]);
  // オーバービューのメンバーの今で人を押したとき: その人の担当の、開いているタスク（#246）
  useEffect(() => {
    if (!assigneeRequest) return;
    setAssigneeFilter(assigneeRequest.login);
    onAssigneeRequestHandled?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [assigneeRequest]);
  // 作るパネルの「くわしく」: 決めた中身を入れて、作る欄を開く
  useEffect(() => {
    if (!draft) return;
    setIssueTitle(draft.title);
    setIssueSelectedLabels(draft.labels);
    setIssueAssignees(draft.assignees);
    setIssueMilestone(draft.milestone ?? undefined);
    setIssueGanttStart(draft.due);
    setIssueGanttEnd(draft.due);
    setShowIssueForm(true);
    onDraftHandled?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft]);
  // マイルストーンで絞る（null は全部）
  const [milestoneFilter, setMilestoneFilter] = useState<MilestoneFilter | null>(null);
  const [stateFilter, setStateFilter] = useState<StateFilter>("open");
  const [sortKey, setSortKey] = useState<SortKey>(loadSort);
  const [group, setGroup] = useState<GroupKey>(loadGroup);
  const [mode, setMode] = useState<ListMode>(loadMode);
  // 「☑ 選ぶ」: 選んだ Issue を、下の帯でまとめて変える。PC はチェックをいつも出し、1 つ選ぶと帯が出る。スマホは「☑ 選ぶ」で出す
  const [picking, setPicking] = useState(false);
  const pickable = !isMobile;
  // スマホの、下から出る絞り込みの板
  const [sheetOpen, setSheetOpen] = useState(false);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [bulkBusy, setBulkBusy] = useState<string | null>(null);
  const [bulkDone, setBulkDone] = useState<string | null>(null);
  // 下の帯を出している（スマホは「☑ 選ぶ」のあいだ。PC は 1 つ以上選んだときと、まとめて変えた結果を出しているあいだ）
  const selecting = picking || (pickable && (picked.size > 0 || bulkBusy !== null || bulkDone !== null));
  // Issue テンプレート（作るフォームを開いたときに読む。プロジェクトを切り替えたら読み直す）
  const [templates, setTemplates] = useState<IssueTemplate[] | null>(null);
  const [templateError, setTemplateError] = useState<string | null>(null);
  const [appliedTemplate, setAppliedTemplate] = useState<IssueTemplate | null>(null);
  const [templateNote, setTemplateNote] = useState<string | null>(null);

  useEffect(() => {
    setTemplates(null);
    setTemplateError(null);
  }, [index.owner, index.repo]);

  useEffect(() => {
    if (!showIssueForm || templates !== null) return;
    let alive = true;
    onListTemplates()
      .then((list) => alive && setTemplates(list))
      .catch((e) => {
        if (!alive) return;
        setTemplateError(String(e));
        setTemplates([]);
      });
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showIssueForm, templates]);

  /** テンプレートを当てる。題名・本文は、空か前のテンプレートのままのときだけ入れ替える（書いた内容は消さない） */
  function applyTemplate(t: IssueTemplate | null) {
    const prev = appliedTemplate;
    const titleUntouched = !issueTitle.trim() || (prev !== null && issueTitle === prev.title);
    const bodyUntouched = !issueBody.trim() || (prev !== null && issueBody === prev.body);
    setTemplateNote(null);
    if (titleUntouched) setIssueTitle(t?.title ?? "");
    if (bodyUntouched) setIssueBody(t?.body ?? "");
    else if (t) setTemplateNote(tr("本文に書いた内容があるので、テンプレートの本文は入れませんでした。本文を消してから選ぶと入ります"));
    setIssueSelectedLabels(t && t.labels.length > 0 ? t.labels : newIssueLabels());
    setAppliedTemplate(t);
  }

  async function placeBuiltinTemplates() {
    const list = await onAddTemplates(BUILTIN_TEMPLATES);
    setTemplates(list);
    setTemplateError(null);
  }

  // 選んでいるあいだは、Esc で選ぶのをやめる
  useEffect(() => {
    if (!selecting) return;
    function onKeyDown(e: KeyboardEvent) {
      if (isEscape(e) && !bulkBusy) quitPicking();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selecting, bulkBusy]);

  function quitPicking() {
    setPicking(false);
    setPicked(new Set());
    setBulkDone(null);
  }

  function togglePick(n: number) {
    setBulkDone(null);
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(n)) next.delete(n);
      else next.add(n);
      return next;
    });
  }

  async function handleIssueCreate() {
    if (!issueTitle.trim()) return;
    const title = issueTitle;
    let body = issueBody;
    // ガントメタデータをbodyに追記
    if (issueGanttStart && issueGanttEnd) {
      const s = issueGanttStart <= issueGanttEnd ? issueGanttStart : issueGanttEnd;
      const e = issueGanttStart <= issueGanttEnd ? issueGanttEnd : issueGanttStart;
      body = body.trimEnd() + "\n" + serializeGanttDates(s, e);
    }
    const labels = [...issueSelectedLabels];
    const milestone = issueMilestone || null;
    const estimate = labels.map(parseEstimateLabel).find((e) => e !== null && e.unit === unit)?.value;
    const assignees = issueAssignees.length > 0 ? [...issueAssignees] : undefined;
    const reminderDt = issueReminderDatetime;
    const reminderCh = [...issueReminderChannels];
    // 即座にフォームを閉じてリセット
    setShowIssueForm(false);
    setIssueTitle("");
    setIssueBody("");
    setIssueMilestone(undefined);
    setIssueSelectedLabels(newIssueLabels());
    setIssueAssignees(currentUser ? [currentUser] : []);
    setIssueReminderDatetime("");
    setReminderOpen(false);
    setIssueGanttStart("");
    setIssueGanttEnd("");
    setAppliedTemplate(null);
    setTemplateNote(null);
    // すぐ一覧に「送っています…」で出して、後ろで送る。見積もりのラベルは、なければ送る前に作って色をそろえる。
    // リマインダーは、届いて番号が付いたら付ける（送れなかったあとの「もう一度」で届いたときも）
    try {
      await onCreateIssue(title, body, labels, milestone, assignees, {
        prepare: estimate ? () => onEnsureEstimateLabel(estimate) : undefined,
        onCreated: reminderDt && reminderCh.length > 0 ? (n) => onAddReminder(n, title, reminderDt, reminderCh) : undefined,
      });
    } catch {
      // 送れなかった Issue は、一覧に「送れませんでした」で残る（「もう一度」「やめる」）
    }
  }

  const categories = ["種別:", SECTION_PREFIX, "状態:", "優先:", ESTIMATE_PREFIX] as const;
  const categoryLabels: Record<string, string> = {
    "種別:": tr("種別"), [SECTION_PREFIX]: tr("セクション"), "状態:": tr("状態"), "優先:": tr("優先"), [ESTIMATE_PREFIX]: tr("見積"),
  };

  const allIssues = [...issues, ...closedIssues];
  // 絞り込み（オープン／クローズの切り替えのほか）に当てはまるか
  const matchesFilters = (issue: GitHubIssue) => {
    // テキスト検索
    if (searchQuery.length >= 1) {
      const raw = searchKey(searchQuery).trim();
      const numMatch = raw.match(/^#?(\d+)$/);
      if (numMatch) {
        if (issue.number !== parseInt(numMatch[1])) return false;
      } else if (raw.length >= 2) {
        if (!searchKey(issue.title).includes(raw) && !(issue.body && searchKey(issue.body).includes(raw))) return false;
      }
    }
    // 担当者フィルタ
    // （スマホで探している間は、自分/全員 の切り替えが隠れるので、「自分」では絞らない）
    if (assigneeFilter && !(phone && searchQuery && assigneeFilter === currentUser)) {
      if (!issue.assignees?.some((a) => a.login === assigneeFilter)) return false;
    }
    // マイルストーン
    if (milestoneFilter === "none" ? issue.milestone : milestoneFilter !== null && issue.milestone?.number !== milestoneFilter) return false;
    // ラベルフィルタ（種類ごとに、どれか／すべて）
    return matchesLabelFilters(issue, filters);
  };
  const baseIssues = stateFilter === "open" ? issues : stateFilter === "closed" ? closedIssues : allIssues;
  const filteredIssues = baseIssues.filter(matchesFilters);

  // マイルストーンの名前（閉じたマイルストーンは一覧にないので、Issue に付いている名前から引く）
  const milestoneTitle = (n: number) =>
    milestones.find((m) => m.number === n)?.title ?? allIssues.find((i) => i.milestone?.number === n)?.milestone?.title;

  // 並べ替えてから、選んだ項目でまとめる（親子は、同じリポジトリの親が一覧に出ているときだけ、その下に並べる）
  const sorted = sortIssues(filteredIssues, sortKey);
  const groups = groupIssues(sorted, group, {
    parentOf: (issue) => {
      const parent = parseIssueApiUrl(issue.parent_issue_url);
      return parent && isSameRepo(parent, index.owner, index.repo) ? parent.number : null;
    },
    stateOrder,
  });
  const rows = groups.flatMap((g) => g.rows);

  // PC・カードのとき: 左に一覧、右に選んだタスクの詳細（表のときは、今まで通り全幅の表と、重ねて出す詳細）
  const splitActive = splitCapable && mode === "card";
  useEffect(() => {
    onSplitChange?.(splitActive);
  }, [splitActive, onSplitChange]);

  // 左右に分けているとき: 下のタスクを選ぶと、右の詳細は下から・上なら上から入れ替わる
  const pickTask = useCallback((n: number) => {
    if (!splitActive || selectedIssue === null) {
      onSelectIssue(n);
      return;
    }
    const dir = stepDirection(rows.map((r) => r.issue.number), selectedIssue, n, "vertical");
    withTransition(() => onSelectIssue(n), ["vt-pick", dir]);
  }, [splitActive, selectedIssue, rows, onSelectIssue]);

  // 新しく入ったカード（メモを投入したときなど。いちどに 3 件まで。プロジェクトを切り替えたときは光らせない）
  const seenIssues = useRef<Set<number> | null>(null);
  const [freshIssues, setFreshIssues] = useState<Set<number>>(new Set());
  // 一覧はすぐに続けて読み直されることがあるので、キラキラと「NEW」を外すのは、読み直しで取り消さない（消えるのは画面を離れたときだけ）
  const freshTimers = useRef<number[]>([]);
  useEffect(() => () => freshTimers.current.forEach((t) => window.clearTimeout(t)), []);
  useEffect(() => {
    // 送っている途中の仮の Issue は数えない（GitHub に届いて番号が付いたときに光らせる）
    const now = new Set(issues.map((i) => i.number).filter((n) => !isSending(n)));
    const before = seenIssues.current;
    seenIssues.current = now;
    if (!before) return;
    const added = [...now].filter((n) => !before.has(n));
    if (added.length === 0 || added.length > 3) return;
    setFreshIssues((prev) => new Set([...prev, ...added]));
    // 入ったところ（カードか表の行）から、少しキラキラ
    freshTimers.current.push(window.setTimeout(() => {
      for (const n of added) sparkleNew(document.querySelector(`.issue-card[data-issue="${n}"], .task-row[data-issue="${n}"]`));
    }, 120));
    freshTimers.current.push(window.setTimeout(() => {
      setFreshIssues((prev) => {
        const next = new Set(prev);
        for (const n of added) next.delete(n);
        return next;
      });
    }, 1800));
  }, [issues]);

  // ↑↓ で上下のタスクへ（文字を打つ欄にいるときは使わない）
  useEffect(() => {
    if (!splitActive || picking) return;
    function onKeyDown(e: KeyboardEvent) {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      const target = e.target instanceof Element ? e.target : null;
      if (target?.closest("input, textarea, select, [contenteditable='true'], .palette-overlay")) return;
      // 送っている途中の仮の Issue は飛ばす（まだ詳細を開けない）
      const order = rows.map((r) => r.issue.number).filter((n) => !isSending(n));
      if (order.length === 0) return;
      const at = selectedIssue === null ? -1 : order.indexOf(selectedIssue);
      const next = e.key === "ArrowDown" ? order[Math.min(order.length - 1, at + 1)] : order[Math.max(0, at === -1 ? 0 : at - 1)];
      e.preventDefault();
      if (next !== selectedIssue) pickTask(next);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [splitActive, picking, rows, selectedIssue, pickTask]);

  // 選んだタスクが一覧の見えるところにあるように
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!splitActive || selectedIssue === null) return;
    listRef.current?.querySelector(`[data-issue="${selectedIssue}"]`)?.scrollIntoView({ block: "nearest" });
  }, [splitActive, selectedIssue]);

  // 左右の境目をドラッグして、左の一覧の幅を変える
  const [splitLeft, setSplitLeft] = useState(loadSplit);
  const [dragging, setDragging] = useState(false);
  const splitRef = useRef<HTMLDivElement>(null);
  function startDrag(e: React.MouseEvent) {
    e.preventDefault();
    const box = splitRef.current?.getBoundingClientRect();
    if (!box) return;
    let last = splitLeft;
    setDragging(true);
    const move = (ev: MouseEvent) => {
      last = clampSplit(((ev.clientX - box.left) / box.width) * 100);
      setSplitLeft(last);
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      setDragging(false);
      try {
        localStorage.setItem(SPLIT_STORE, String(Math.round(last)));
      } catch {
        // 覚えられなくても、今の幅は使える
      }
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  // 今の見方（保存した見方と比べる・保存する形）。担当が自分なら「自分」として持つ
  const currentView: ViewSettings = {
    filters,
    assignee: assigneeFilter && assigneeFilter === currentUser ? ME : assigneeFilter,
    ...(milestoneFilter !== null ? { milestone: milestoneFilter } : {}),
    state: stateFilter,
    sort: sortKey,
    group,
    mode,
  };

  // 並び・まとめ方を変えたら、カードが新しい場所まで動いていく
  function changeSort(v: SortKey) {
    withTransition(() => setSortKey(v), ["vt-reorder"]);
    store(SORT_STORE, v);
  }

  function changeGroup(v: GroupKey) {
    withTransition(() => setGroup(v), ["vt-reorder"]);
    store(GROUP_STORE, v);
  }

  function changeMode(v: ListMode) {
    setMode(v);
    store(MODE_STORE, v);
  }

  /** 保存した見方を当てる（「自分」は開いた人に読み替える） */
  function applyView(v: SavedView) {
    onFiltersChange(v.filters);
    chooseAssignee(v.assignee === ME ? currentUser : v.assignee);
    setMilestoneFilter(v.milestone ?? null);
    setStateFilter(v.state);
    changeSort(v.sort);
    changeGroup(v.group);
    changeMode(v.mode);
  }

  // 「フィルタ」にまとめた絞り込み（種別・セクション・状態・優先・見積のラベル、担当者、マイルストーン、表示）
  const filterProps: TaskFilterProps = {
    // 決まった区分のあとに、チームが足した区分（#282）
    categories: [...categories.map((cat) => ({ prefix: cat, name: categoryLabels[cat], labels: labels.filter((l) => inCategory(l.name, cat)) })), ...addedCategories(labels)]
      .filter((c) => c.labels.length > 0),
    filters,
    onFiltersChange,
    assignee: assigneeFilter,
    onAssigneeChange: chooseAssignee,
    currentUser,
    collaborators,
    milestone: milestoneFilter,
    onMilestoneChange: setMilestoneFilter,
    milestones,
    milestoneTitle,
    state: stateFilter,
    onStateChange: setStateFilter,
  };


  // 送っている途中の仮の Issue は、まとめて変える相手にしない（GitHub にまだ番号がない）
  const pickedIssues = allIssues.filter((i) => picked.has(i.number) && !isSending(i.number));

  async function runBulk(action: BulkAction) {
    if (action.kind === "estimate" && action.value !== null) await onEnsureEstimateLabel(action.value);
    let targets = pickedIssues.filter((i) =>
      action.kind === "close" || action.kind === "status" || action.kind === "schedule" ? i.state === "open" : action.kind === "reopen" ? i.state === "closed" : true
    );
    // 見積もりから日程: ガントの仮の日程と同じ置き方。日程があるか見積もりのないタスクは、そのまま
    const plans = action.kind === "schedule" ? plansFor(targets, allIssues, localToday()) : null;
    const skipped = plans ? targets.length - plans.size : 0;
    if (plans) targets = targets.filter((i) => plans.has(i.number));
    if (targets.length === 0) {
      if (plans) setBulkDone(tr("日程を決められるタスクはありません（日程があるか、見積もりがありません）"));
      return;
    }
    setBulkDone(null);
    let done = 0;
    let failed = 0;
    let lastWhy = "";
    // まとめて完了にしたものは、知らせの「元に戻す」で開き直せる（#232）
    const closedNow: number[] = [];
    for (const issue of targets) {
      setBulkBusy(tr("{v} / {length} 件目…", { v: done + failed + 1, length: targets.length }));
      const why = await applyBulk(action, issue, plans);
      if (why === null) {
        done++;
        if (action.kind === "close") closedNow.push(issue.number);
      } else {
        failed++;
        lastWhy = why;
      }
    }
    setBulkBusy(null);
    setPicked(new Set());
    setBulkDone(
      bulkMessage(action, done) +
        (skipped ? tr("（{skipped} 件は日程があるか見積もりがないので、そのまま）", { skipped }) : "") +
        (failed ? tr("（{failed} 件はできませんでした。{lastWhy}）", { failed, lastWhy }) : ""),
    );
    if (action.kind === "close" && done > 0) {
      celebrateDone(tr("{done} 件", { done }), undefined, undefined, () => {
        void (async () => {
          for (const n of closedNow) await onReopen(n, true);
        })();
      });
    }
  }

  /** 1 件に行う。変えるところがなければ、できたものとする */
  async function applyBulk(action: BulkAction, issue: GitHubIssue, plans: Map<number, TentativePlan> | null): Promise<WriteFailure> {
    const names = issue.labels.map((l) => l.name);
    switch (action.kind) {
      case "close":
        return onClose(issue.number);
      case "reopen":
        return onReopen(issue.number);
      case "status":
        return onStatusChange(issue.number, action.label);
      case "label": {
        if (names.includes(action.label)) return null;
        // 優先は 1 つだけ（付け替える）
        const kept = action.label.startsWith("優先:") ? names.filter((n) => !n.startsWith("優先:")) : names;
        return onUpdateIssue(issue.number, { labels: [...kept, action.label] });
      }
      case "milestone":
        if ((issue.milestone?.number ?? null) === action.number) return null;
        return onUpdateIssue(issue.number, { milestone: action.number });
      case "assignee":
        return onUpdateIssue(issue.number, { assignees: action.login ? [action.login] : [] });
      case "estimate":
        {
          const e = estimateOf(issue);
          if (action.value === null ? e === null : e?.unit === unit && e.value === action.value) return null;
          return onUpdateIssue(issue.number, { labels: withEstimate(names, action.value, unit) });
        }
      case "schedule": {
        const p = plans?.get(issue.number);
        if (!p) return null;
        return onUpdateIssue(issue.number, { body: withGanttDates(issue.body, p.start, p.end) });
      }
    }
  }

  // スマホ: まとめて変えた結果は、画面の下の知らせに出す
  useEffect(() => {
    if (phone && bulkDone) snack({ text: bulkDone });
  }, [phone, bulkDone]);

  // 一覧（表か、まとまりごとのカード）と、ないときの知らせ
  const list = (
    <>
      {mode === "table" && rows.length > 0 ? (
        <IssueTable groups={groups} onSelect={onSelectIssue} picking={picking} pickable={pickable} picked={picked} onTogglePick={togglePick} fresh={freshIssues} />
      ) : (
        groups.map((g) => (
          <Fragment key={g.title || "all"}>
            {g.title && (
              <div className="task-group-head">
                {trx("{title}<0>{length} 件</0>", { title: groupHeading(g.title), length: g.rows.length }, [<span />])}
                <EstimateSumText sum={sumEstimates(g.rows.map((r) => r.issue), unit)} />
              </div>
            )}
            {g.rows.map(({ issue, depth }, i) => phone ? (
              <PhoneCard key={issue.number} issue={issue} columns={columns} only={searchQuery ? undefined : assigneeFilter || undefined}
                onClose={onClose} onReopen={onReopen} onPromote={onPromote} onStatusChange={onStatusChange} onSelect={onSelectIssue}
                depth={depth} index={i} fresh={freshIssues.has(issue.number)}
                picking={picking} picked={picked.has(issue.number)} onTogglePick={togglePick} />
            ) : (
              <IssueCard key={issue.number} issue={issue}
                onClose={onClose} onReopen={onReopen}
                onPromote={onPromote} onStatusChange={onStatusChange}
                onSelect={pickTask}
                depth={depth}
                index={i}
                fresh={freshIssues.has(issue.number)}
                picking={picking} pickable={pickable} picked={picked.has(issue.number)} onTogglePick={togglePick}
                selected={splitActive && selectedIssue === issue.number} />
            ))}
          </Fragment>
        ))
      )}
      {filteredIssues.length === 0 && status && isLoadError(status) ? (
        <div className="error-message">
          <p className="error-message__title">⚠️ {status}</p>
          <p className="error-message__detail">{tr("設定画面でリポジトリやトークンを確認してください。")}</p>
        </div>
      ) : filteredIssues.length === 0 ? (
        <p className="empty-message">{tr("イシューがありません")}</p>
      ) : null}
    </>
  );

  const pickAll = () => {
    setBulkDone(null);
    setPicked(new Set(rows.map((r) => r.issue.number).filter((n) => !isSending(n))));
  };
  const bulkProps = {
    count: pickedIssues.length,
    hasOpen: pickedIssues.length === 0 || pickedIssues.some((i) => i.state === "open"),
    hasClosed: pickedIssues.some((i) => i.state === "closed"),
    labels, milestones, collaborators, currentUser,
    busy: bulkBusy,
    message: bulkDone,
    onRun: runBulk,
    onSelectAll: pickAll,
    onQuit: quitPicking,
  };

  // 作る欄の中身。テンプレート・題・本文は、PC（一覧の上の欄）とスマホ（下から出るパネル）で同じ物を使う
  const templateBox = (
    <>
      <TemplatePicker
        templates={templates}
        selected={appliedTemplate?.file ?? null}
        onSelect={applyTemplate}
        onPlaceBuiltins={placeBuiltinTemplates}
        error={templateError}
        compact={!phone}
      />
      {templateNote && <p className="issue-templates-note">{templateNote}</p>}
    </>
  );
  const titleBox = (
      <div style={{ position: "relative" }}>
        <input value={issueTitle}
          onChange={(e) => { setIssueTitle(e.target.value); setShowSuggestions(true); }}
          onFocus={() => setShowSuggestions(true)}
          onBlur={() => setTimeout(() => setShowSuggestions(false), 200)}
          placeholder={phone ? tr("タイトル") : undefined} aria-label={tr("タイトル")} className="input-full" />
        {showSuggestions && suggestions.length > 0 && (
          <div className="suggestion-dropdown">
            {suggestions.map((s) => (
              <button key={s.number} className="suggestion-item"
                onMouseDown={(e) => { e.preventDefault(); onSelectIssue(s.number); setShowSuggestions(false); }}>
                <span className={`suggestion-state suggestion-state--${s.state}`}>
                  {s.state === "open" ? "●" : "○"}
                </span>
                <span className="suggestion-number">{issueRef(s.number)}</span>
                <span className="suggestion-title">{s.title}</span>
              </button>
            ))}
          </div>
        )}
      </div>
  );
  const bodyBox = (
      <textarea ref={bodyRef} value={issueBody} onChange={(e) => setIssueBody(e.target.value)}
        placeholder={phone ? tr("本文（タスクリストは - [ ] で記述）") : undefined} aria-label={tr("本文")} className="textarea-full"
        // テンプレートの本文が見えるよう、選んだら高くする
        style={appliedTemplate ? { height: "180px" } : undefined} />
  );
  const todoButton = (
      <button type="button" className="btn-sm form-add-todo"
        onClick={() => {
          const ta = bodyRef.current;
          if (!ta) return;
          const pos = ta.selectionStart ?? issueBody.length;
          const before = issueBody.substring(0, pos);
          const after = issueBody.substring(pos);
          const prefix = before.length > 0 && !before.endsWith("\n") ? "\n" : "";
          const newBody = before + prefix + "- [ ] " + after;
          setIssueBody(newBody);
          requestAnimationFrame(() => {
            const cursor = pos + prefix.length + 6;
            ta.focus();
            ta.setSelectionRange(cursor, cursor);
          });
        }}>{tr("+ タスク項目")}</button>
  );
  const formBody = (
    <>
      {templateBox}
      {titleBox}
      {bodyBox}
      {todoButton}
      <div className="label-selector">
        {issueSelectedLabels.filter((name) => !labels.some((l) => l.name === name)).map((name) => (
          <span key={name} className="label-chip active label-chip--new" title={tr("まだリポジトリにないラベルです（作るときに GitHub が作ります）")}
            onClick={() => setIssueSelectedLabels(issueSelectedLabels.filter((n) => n !== name))}>
            {labelText(name)}
          </span>
        ))}
        {labels.filter((l) => !l.name.startsWith(ESTIMATE_PREFIX)).map((l) => {
          const active = issueSelectedLabels.includes(l.name);
          return (
            <span
              key={l.name}
              className={`label-chip ${active ? "active" : ""}`}
              onClick={() => {
                if (active) setIssueSelectedLabels(issueSelectedLabels.filter((n) => n !== l.name));
                else setIssueSelectedLabels([...issueSelectedLabels, l.name]);
              }}
              style={{
                color: labelInk(l.color),
                backgroundColor: `#${l.color}`,
              }}
            >
              {labelText(l.name)}
            </span>
          );
        })}
      </div>
      {/* 見積もり（ラベル「見積:3pt」など。1 つだけ） */}
      <div className="est-row est-row--form">
        <span className="est-row-label">{tr("📏 見積もり")}</span>
        <EstimatePicker
          value={issueSelectedLabels.map(parseEstimateLabel).find((e) => e !== null) ?? null}
          onChange={(v) => setIssueSelectedLabels(withEstimate(issueSelectedLabels, v, unit))}
          showGuide={false}
        />
      </div>
      <select value={issueMilestone || ""} onChange={(e) => setIssueMilestone(e.target.value ? parseInt(e.target.value) : undefined)} className="select-sm">
        <option value="">{tr("マイルストーンなし")}</option>
        {milestones.map((m) => (
          <option key={m.number} value={m.number}>{m.title}</option>
        ))}
      </select>
      {collaborators.length > 0 && (
        <div style={{ marginTop: "4px" }}>
          <span className="form-label">{tr("担当者:")}</span>
          <div className="label-selector" style={{ marginTop: "4px" }}>
            {collaborators.map((c) => {
              const active = issueAssignees.includes(c.login);
              return (
                <span
                  key={c.login}
                  className={`assignee-chip ${active ? "active" : ""}`}
                  onClick={() => {
                    if (active) setIssueAssignees(issueAssignees.filter((a) => a !== c.login));
                    else setIssueAssignees([...issueAssignees, c.login]);
                  }}
                >
                  <Avatar login={c.login} url={c.avatar_url} className="avatar-sm" />
                  {nick(c.login)}
                </span>
              );
            })}
          </div>
        </div>
      )}
      {/* ガント日程 */}
      <div className="form-line">
        <span className="form-label">{tr("日程:")}</span>
        <input type="date" value={issueGanttStart} onChange={(e) => setIssueGanttStart(e.target.value)}
          className="form-date" />
        <span className="form-tilde">〜</span>
        <input type="date" value={issueGanttEnd} onChange={(e) => setIssueGanttEnd(e.target.value)}
          className="form-date" />
        <span className="form-hint">{tr("(ガント)")}</span>
      </div>
      {/* リマインダー設定 */}
      <div style={{ marginTop: "4px" }}>
        <span className="form-label">{tr("リマインダー (任意):")}</span>
        <div className="form-line form-line--wrap">
          <input type="datetime-local" value={issueReminderDatetime}
            onChange={(e) => setIssueReminderDatetime(e.target.value)}
            className="form-date" />
          <label className="form-check">
            <input type="checkbox" checked={issueReminderChannels.includes("os")}
              onChange={(e) => {
                if (e.target.checked) setIssueReminderChannels([...issueReminderChannels, "os"]);
                else setIssueReminderChannels(issueReminderChannels.filter((c) => c !== "os"));
              }} />
            OS
          </label>
          <label className="form-check">
            <input type="checkbox" checked={issueReminderChannels.includes("discord")}
              onChange={(e) => {
                if (e.target.checked) setIssueReminderChannels([...issueReminderChannels, "discord"]);
                else setIssueReminderChannels(issueReminderChannels.filter((c) => c !== "discord"));
              }} />
            Discord
          </label>
        </div>
      </div>
    </>
  );

  return (
    // 表のときは、列が入るように横いっぱいに使う
    <div className={`content${phone ? " phone-list" : ""}${splitActive ? " task-split-page" : mode === "table" ? " task-table-page" : ""}${selecting ? " task-picking" : ""}`}>
      {/* 検索・絞り込み（メモの投入は、画面の下の角の 📝 か Ctrl+M から）。スマホは検索・絞り込み・＋ だけにして、ほかは下から出る板へ */}
      {phone ? (
        <PhoneListTop issues={filteredIssues} state={stateFilter} conditions={filterTexts({ ...filterProps, assignee: "" })}
          person={searchQuery || !assigneeFilter ? tr("全員") : assigneeFilter === currentUser ? tr("自分") : nick(assigneeFilter)} />
      ) : (
      <div className={`toolbar task-toolbar${isMobile ? " m-compact" : ""}`}>
        <div className="search-bar">
          <input value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={isMobile ? tr("Issue を検索...") : tr("検索")}
            className="search-input" />
          {searchQuery && (
            <button className="search-clear" onClick={() => setSearchQuery("")}>×</button>
          )}
        </div>
        {isMobile ? (
          <>
            <button type="button" className={`btn-sm m-filter-btn${filterCount(filterProps) ? " on" : ""}`} onClick={() => setSheetOpen(true)}>
              {tr("表示するタスク")}{filterCount(filterProps) > 0 && <span className="m-filter-n">{filterCount(filterProps)}</span>}
            </button>
            <button type="button" onClick={() => setShowIssueForm(!showIssueForm)} className="btn-sm m-add-btn" aria-label={showIssueForm ? tr("作るのをやめる") : tr("イシューを作る")}>
              {showIssueForm ? "×" : "＋"}
            </button>
          </>
        ) : (
        <>
        <TaskFilterButton {...filterProps} />
        <span className="list-mode" role="group" aria-label={tr("見せ方")}>
          {(["card", "table"] as ListMode[]).map((m) => (
            <button key={m} type="button" className={mode === m ? "on" : ""} aria-pressed={mode === m} onClick={() => changeMode(m)}>
              {m === "card" ? tr("カード") : tr("表")}
            </button>
          ))}
        </span>
        {/* 並び・まとめる・保存した見方は「見方 ▾」の 1 つに（#311） */}
        <SavedViewsMenu views={savedViews} current={currentView} onApply={applyView} onSave={onSaveViews} milestoneTitle={milestoneTitle}
          extra={
            <>
              <span>{tr("並び")}</span>
              <select value={sortKey} className="select-sm" aria-label={tr("並び")} onChange={(e) => changeSort(e.target.value as SortKey)}>
                {(Object.keys(SORT_LABELS) as SortKey[]).map((k) => (
                  <option key={k} value={k}>{SORT_LABELS[k]}</option>
                ))}
              </select>
              <span>{tr("まとめる")}</span>
              <select value={group} className="select-sm" aria-label={tr("まとめる")} onChange={(e) => changeGroup(e.target.value as GroupKey)}>
                {(Object.keys(GROUP_LABELS) as GroupKey[]).map((k) => (
                  <option key={k} value={k}>{GROUP_LABELS[k]}</option>
                ))}
              </select>
            </>
          } />
        {/* 見積の合計は、件数の title へ */}
        <span className="issue-count task-list-count" title={estimateTotalText(sumEstimates(filteredIssues, unit))}>
          {trx("{length} 件", { length: filteredIssues.length })}
        </span>
        <button onClick={onRefresh} className="btn-sm" title={tr("更新")} aria-label={tr("更新")}>↻</button>
        <button onClick={() => setShowIssueForm(!showIssueForm)} className="btn-sm">
          {showIssueForm ? "×" : tr("+ イシュー作成")}
        </button>
        </>
        )}
      </div>
      )}
      {phone && (
        <PhoneTaskBar search={searchQuery} onSearch={setSearchQuery} onOpenNumber={onOpenNumber} filter={filterProps} count={filteredIssues.length}
          sort={sortKey} onSort={changeSort} group={group} onGroup={changeGroup} mode={mode} onMode={changeMode} onRefresh={onRefresh}
          savedViews={<SavedViewsMenu views={savedViews} current={currentView} onApply={applyView} onSave={onSaveViews} milestoneTitle={milestoneTitle} />}
          picking={picking} onPick={() => setPicking(true)} onQuitPick={quitPicking} onPickAll={pickAll} pickedCount={pickedIssues.length} busy={bulkBusy}
          bulk={(close) => <BulkBar {...bulkProps} sheet onRun={(a) => { close(); void runBulk(a); }} />} />
      )}
      {/* かけている絞り込み（× で外す） */}
      {!phone && <TaskFilterChips {...filterProps} />}
      {isMobile && !phone && (
        <MobileSheet
          open={sheetOpen}
          title={tr("表示するタスク")}
          onClose={() => setSheetOpen(false)}
          footer={
            <>
              <button type="button" className="btn-sm" disabled={filterCount(filterProps) === 0} onClick={() => clearAll(filterProps)}>{tr("すべて外す")}</button>
              <button type="button" className="btn-primary" onClick={() => setSheetOpen(false)}>{trx("{length} 件を見る", { length: filteredIssues.length })}</button>
            </>
          }
        >
          <SheetRow label={tr("並び")}>
            <select value={sortKey} className="select-sm" aria-label={tr("並び")} onChange={(e) => changeSort(e.target.value as SortKey)}>
              {(Object.keys(SORT_LABELS) as SortKey[]).map((k) => (
                <option key={k} value={k}>{SORT_LABELS[k]}</option>
              ))}
            </select>
          </SheetRow>
          <SheetRow label={tr("まとめる")}>
            <select value={group} className="select-sm" aria-label={tr("まとめる")} onChange={(e) => changeGroup(e.target.value as GroupKey)}>
              {(Object.keys(GROUP_LABELS) as GroupKey[]).map((k) => (
                <option key={k} value={k}>{GROUP_LABELS[k]}</option>
              ))}
            </select>
          </SheetRow>
          <SheetRow label={tr("見せ方")}>
            <span className="list-mode" role="group" aria-label={tr("見せ方")}>
              {(["card", "table"] as ListMode[]).map((m) => (
                <button key={m} type="button" className={mode === m ? "on" : ""} aria-pressed={mode === m} onClick={() => changeMode(m)}>
                  {m === "card" ? tr("カード") : tr("表")}
                </button>
              ))}
            </span>
          </SheetRow>
          <SheetRow label={tr("保存した見方")}>
            <SavedViewsMenu views={savedViews} current={currentView} onApply={applyView} onSave={onSaveViews} milestoneTitle={milestoneTitle} />
          </SheetRow>
          <TaskFilterGroups {...filterProps} />
          <SheetRow label={tr("ほか")}>
            <button type="button" className={`btn-sm${picking ? " task-list-picking" : ""}`}
              onClick={() => { setSheetOpen(false); if (picking) quitPicking(); else setPicking(true); }}>
              {tr("☑ 選んでまとめて変える")}
            </button>
            <button type="button" onClick={() => { setSheetOpen(false); onRefresh(); }} className="btn-sm">{tr("更新")}</button>
          </SheetRow>
        </MobileSheet>
      )}

      {/* Issue作成フォーム */}
      {phone && (
        <MobileSheet open={showIssueForm} title={tr("タスクを作る")} onClose={() => setShowIssueForm(false)}
          footer={<button type="button" className="m-go" disabled={!issueTitle.trim()} onClick={handleIssueCreate}>{tr("作成")}</button>}>
          <div className="m-form phone-form">{formBody}</div>
        </MobileSheet>
      )}
      {showIssueForm && !phone && (
        <div className="form-card">
          <CreateForm
            write={
              <>
                {templateBox}
                <div className="cf-label"><span>{tr("タイトル")}</span>{titleBox}</div>
                <div className="cf-label cf-body"><span>{tr("本文")}</span>{bodyBox}</div>
                {todoButton}
              </>
            }
            pick={
              <>
                <LabelRows available={labels} value={issueSelectedLabels} onChange={setIssueSelectedLabels} />
                {collaborators.length > 0 && (
                  <FieldRow name={tr("担当")}>
                    {collaborators.map((c) => {
                      const on = issueAssignees.includes(c.login);
                      return (
                        <PickChip key={c.login} on={on} onClick={() => setIssueAssignees(on ? issueAssignees.filter((a) => a !== c.login) : [...issueAssignees, c.login])}>
                          <Avatar login={c.login} url={c.avatar_url} className="avatar-sm" />{nick(c.login)}
                        </PickChip>
                      );
                    })}
                  </FieldRow>
                )}
                {milestones.length > 0 && (
                  <FieldRow name={tr("マイルストーン")}>
                    <select value={issueMilestone || ""} aria-label={tr("マイルストーン")} onChange={(e) => setIssueMilestone(e.target.value ? parseInt(e.target.value) : undefined)} className="select-sm">
                      <option value="">{tr("なし")}</option>
                      {milestones.map((m) => <option key={m.number} value={m.number}>{m.title}</option>)}
                    </select>
                  </FieldRow>
                )}
                <FieldRow name={tr("日程")}>
                  <input type="date" value={issueGanttStart} aria-label={tr("開始日")} onChange={(e) => setIssueGanttStart(e.target.value)} className="form-date" />
                  <span className="form-tilde">〜</span>
                  <input type="date" value={issueGanttEnd} aria-label={tr("終了日")} onChange={(e) => setIssueGanttEnd(e.target.value)} className="form-date" />
                </FieldRow>
                <FieldRow name={tr("リマインダー")}>
                  {reminderOpen ? (
                    <>
                      <input type="datetime-local" value={issueReminderDatetime} aria-label={tr("リマインダー")} autoFocus onChange={(e) => setIssueReminderDatetime(e.target.value)} className="form-date" />
                      {(["os", "discord"] as const).map((c) => (
                        <PickChip key={c} on={issueReminderChannels.includes(c)}
                          onClick={() => setIssueReminderChannels(issueReminderChannels.includes(c) ? issueReminderChannels.filter((x) => x !== c) : [...issueReminderChannels, c])}>
                          {c === "os" ? "OS" : "Discord"}
                        </PickChip>
                      ))}
                      <button type="button" className="cf-x" aria-label={tr("リマインダーをやめる")} title={tr("リマインダーをやめる")} onClick={() => { setIssueReminderDatetime(""); setReminderOpen(false); }}>×</button>
                    </>
                  ) : (
                    <button type="button" className="nc-chip cf-more" onClick={() => setReminderOpen(true)}>{tr("+ 追加")}</button>
                  )}
                </FieldRow>
              </>
            }
            foot={
              <>
                <button type="button" className="btn-sm" onClick={() => setShowIssueForm(false)}>{tr("やめる")}</button>
                <button type="button" className="btn-primary" disabled={!issueTitle.trim()} onClick={handleIssueCreate}>{tr("作成")}</button>
              </>
            }
          />
        </div>
      )}

      {/* Issue一覧。PC・カードのときは、左に一覧・右に選んだタスクの詳細 */}
      {splitActive ? (
        <div className={`task-split${dragging ? " task-split--dragging" : ""}`} ref={splitRef}>
          <div className="task-split-list" ref={listRef} style={{ width: `${splitLeft}%` }}>
            {list}
          </div>
          <div className="task-split-grip" role="separator" aria-orientation="vertical" title={tr("ドラッグで幅を変える")} onMouseDown={startDrag} />
          <div className="task-split-detail">
            {detail}
          </div>
        </div>
      ) : (
        list
      )}

      {selecting && !phone && <BulkBar {...bulkProps} />}
    </div>
  );
}
