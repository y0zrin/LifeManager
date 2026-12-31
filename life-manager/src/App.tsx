import { useState, useEffect, useCallback, useMemo, useRef } from "react";
import { invoke } from "./lib/invoke";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
import { check } from "@tauri-apps/plugin-updater";
import { exit, relaunch } from "@tauri-apps/plugin-process";
import { onBackButtonPress } from "@tauri-apps/api/app";
import type { PluginListener } from "@tauri-apps/api/core";
import { useGitHub } from "./hooks/useGitHub";
import { useLocalFolders } from "./hooks/useLocalFolders";
import { useGit } from "./hooks/useGit";
import { useGitActions } from "./hooks/useGitActions";
import { useDisplaySettings } from "./hooks/useDisplaySettings";
import { useOverlayScrollGuard } from "./hooks/useOverlayScrollGuard";
import { useHistory } from "./hooks/useHistory";
import { useOffline } from "./hooks/useOffline";
import { useRemoteRefresh } from "./hooks/useRemoteRefresh";
import { useOutsideChanges } from "./hooks/useOutsideChanges";
import { isMobile, THIS_DEVICE } from "./lib/platform";
import { isSending, isTemporary, issueRef } from "./lib/issueRef";
import { ancestors, homeBranches, listBranchEntries, type BranchEntry } from "./lib/history";
import { DashboardView } from "./components/views/DashboardView";
import { KanbanView } from "./components/views/KanbanView";
import { MilestoneView } from "./components/views/MilestoneView";
import { SettingsView, type SettingsPane, type UpdateCheck } from "./components/views/SettingsView";
import { RoutinesView } from "./components/views/RoutinesView";
import { TimelineView } from "./components/views/TimelineView";
import { GanttView } from "./components/views/GanttView";
import { WorkView, EMPTY_DRAFT, loadWorkIssue, type CommitDraft } from "./components/views/WorkView";
import { BranchesView } from "./components/views/BranchesView";
import { PhoneBranches, PhoneHistoryWait } from "./components/phone/PhoneBranches";
import { OverviewView } from "./components/views/OverviewView";
import { PullsView } from "./components/views/PullsView";
import { ActionsView } from "./components/views/ActionsView";
import { useActions } from "./hooks/useActions";
import { ReleasesView } from "./components/views/ReleasesView";
import { ActivityView } from "./components/views/ActivityView";
import { useActivity } from "./hooks/useActivity";
import { useNotices } from "./hooks/useNotices";
import { NoticeToasts } from "./components/notices/NoticeToasts";
import { NoticesDrawer } from "./components/notices/NoticesDrawer";
import { HelpDialog } from "./components/notices/HelpDialog";
import { lastGitFailure } from "./lib/gitFailure";
import { useSendingCount } from "./lib/sending";
import { SendingBird, SendingContext } from "./components/common/Sending";
import { Buncho } from "./components/common/Buncho";
import type { HelpContext } from "./lib/help";
import { noticeAction, type Notice, type StartWith } from "./lib/notices";
import type { PullDetail } from "./lib/pulls";
import { GitToolbar } from "./components/git/GitToolbar";
import { GitNotices } from "./components/git/GitNotices";
import { ConflictNotice } from "./components/git/ConflictNotice";
import { Celebration } from "./components/common/Celebration";
import { MilestoneCelebration } from "./components/milestones/MilestoneCelebration";
import { useMilestoneClear } from "./hooks/useMilestoneClear";
import { GitDialog } from "./components/git/GitDialog";
import { ContextMenu, type MenuSpec } from "./components/git/ContextMenu";
import { CommitDetail } from "./components/git/CommitDetail";
import { GitignoreEditor } from "./components/git/GitignoreEditor";
import { boardColumns, DEFAULT_COLUMNS } from "./lib/board";
import { EstimateUnitContext } from "./components/common/EstimateChip";
import { SetupDialog } from "./components/git/SetupDialog";
import { setupStatus as readSetupStatus } from "./lib/git";
import * as gitApi from "./lib/git";
import { CommandPalette } from "./components/common/CommandPalette";
import { IssueDetailModal } from "./components/common/IssueDetailModal";
import { IssueIndexContext, type IssueIndex } from "./components/common/SubIssueMarks";
import { MentionContext } from "./components/common/MentionTextarea";
import { SyncIndicator } from "./components/common/SyncIndicator";
import { ConflictDialog } from "./components/common/ConflictDialog";
import { SetupView } from "./components/views/SetupView";
import { MobileMenu, MenuTodos, type MenuTile } from "./components/views/MobileMenu";
import { TeamWork } from "./components/views/TeamWork";
import { closeTopLayer } from "./lib/back";
import { pullDetail } from "./lib/pulls";
import { MOVE_GRACE, isMissing, staysOnMove } from "./lib/statusLine";
import { PhoneStatus } from "./components/common/PhoneStatus";
import { ThemePicker, markThemeChosen, needsThemeChoice } from "./components/common/ThemePicker";
import { applyTheme, type Theme } from "./lib/theme";
import { InsightsView } from "./components/views/InsightsView";
import { useMediaQuery } from "./hooks/useMediaQuery";
import { adoptLogin, currentAccount, forgetAccount, isSetupPending, listAccounts, markSetupPending, restoreAccount, SIGNED_OUT_STORE, stashAccount, switchAccount, type TokenReport } from "./lib/auth";
import { TokenBanner } from "./components/common/TokenBanner";
import { AccountMenu, LocalPerson } from "./components/common/AccountMenu";
import { brokenNotice, hiddenViews, isLocalProject, projectName } from "./lib/project";
import { listen } from "@tauri-apps/api/event";
import { RepoSwitcher } from "./components/common/RepoSwitcher";
import { RepoPicker } from "./components/common/RepoPicker";
import { AccountPicker } from "./components/common/AccountPicker";
import { AddRepoWizard } from "./components/common/AddRepoWizard";
import { NotGitFolder } from "./components/common/NotGitFolder";
import { MemoBarButton, MemoFab } from "./components/common/MemoFab";
import type { GitCommit, GitFileChange, GitHubIssue, GitSetupStatus, Project, ViewType, WriteFailure } from "./lib/types";
import type { LabelFilters } from "./lib/taskList";
import "./App.css";
import "./phone.css";
import { isEscape } from "./lib/keys";
import { usePhoneRoot } from "./hooks/usePhone";
import { PhoneFoot, PhoneMemoContext, PhoneSlotContext } from "./components/phone/PhoneBar";
import { PhoneHead } from "./components/phone/PhoneHead";
import { PhoneMenu, type PhoneTile } from "./components/phone/PhoneMenu";
import { PhoneNums, PhoneStates } from "./components/phone/PhoneStats";
import { PhoneTodos } from "./components/phone/PhoneTodos";
import { RepoSheet } from "./components/phone/RepoSheet";
import { openMemo } from "./lib/memo";
import { PhoneCreate } from "./components/phone/PhoneCreate";
import type { TaskDraft } from "./lib/create";
import type { Todo } from "./lib/activity";
import { manualSection, openManual } from "./lib/manual";
import { motionOn, setMotionEnabled, stepDirection, withTransition } from "./lib/motion";
import { tr, trx, jaOf } from "./lib/i18n";
import { nick, nicknameOf } from "./lib/nickname";

/** phone: スマホの下の帯での名前（長いものは \n で 2 行に。となりとくっつかないように） */
type NavItem = { key: ViewType; icon: string; label: string; phone?: string };

// サイドバーの並び: ホーム（オーバービュー・ヒストリー）→ タスク系（作業から）→ リポジトリ系。設定はいちばん下。
// タスク系は、マイルストーンを作る → ボードでタスクを足す（マイルストーンに入れる）→ 日時・見積もりを入れてガントへ、の順。
// ルーチンは使う回数が少なく、タスク一覧は補助なので下に
const HOME_GROUP = tr("ホーム");
const INSIGHTS_ITEM: NavItem = { key: "insights", icon: "📈", label: tr("オーバービュー"), phone: tr("オーバー\nビュー") };
const HOME_ITEMS: NavItem[] = [INSIGHTS_ITEM, { key: "activity", icon: "📰", label: tr("ヒストリー") }];
const WORK_ITEM: NavItem = { key: "work", icon: "✏️", label: tr("作業をする") };
const TASK_ITEMS: NavItem[] = [
  WORK_ITEM,
  { key: "milestones", icon: "🎯", label: tr("マイルストーン"), phone: tr("マイル\nストーン") },
  { key: "kanban", icon: "📊", label: tr("ボード") },
  { key: "gantt", icon: "📐", label: tr("ガント") },
  { key: "timeline", icon: "📅", label: tr("日誌") },
  { key: "routines", icon: "🔄", label: tr("ルーチン") },
  { key: "dashboard", icon: "📋", label: tr("タスク一覧"), phone: tr("タスク\n一覧") },
];
const BRANCHES_ITEM: NavItem = { key: "branches", icon: "🌿", label: tr("ブランチ") };
const REPO_ITEMS: NavItem[] = [
  BRANCHES_ITEM,
  { key: "overview", icon: "🗺️", label: tr("全体図") },
  { key: "pulls", icon: "🔃", label: tr("プルリク") },
  { key: "actions", icon: "▶️", label: "Actions" },
  { key: "releases", icon: "🏷️", label: tr("リリース") },
];
const SETTINGS_ITEM: NavItem = { key: "settings", icon: "⚙️", label: tr("設定") };
const ALL_NAV_ITEMS: NavItem[] = [...HOME_ITEMS, ...TASK_ITEMS, ...REPO_ITEMS, SETTINGS_ITEM];
// スマホの下のドック（#203・#214）: メニュー・ボード・マイルストーン・日誌・設定。ほかの画面はメニューから開く。
// ヒストリーの「あなたがすること」の数は、メニューに出す（ドックのメニューにも数を付ける）
const MENU_ITEM: NavItem = { key: "menu", icon: "🏠", label: tr("メニュー") };
const MOBILE_NAV_ITEMS: NavItem[] = [
  MENU_ITEM,
  { key: "kanban", icon: "📊", label: tr("ボード") },
  { key: "milestones", icon: "🎯", label: tr("マイルストーン"), phone: tr("マイル\nストーン") },
  { key: "timeline", icon: "📅", label: tr("日誌") },
  { key: "settings", icon: "⚙️", label: tr("設定") },
];
// スマホの画面（1.1.1）のドック: 設定はメニューの札へ移し、いちばん使うタスク一覧を入れる
const PHONE_DOCK: NavItem[] = [MENU_ITEM, { key: "dashboard", icon: "📋", label: tr("タスク") }, ...MOBILE_NAV_ITEMS.filter((i) => i.key !== "menu" && i.key !== "settings")];
// スマホのメニューに並べる画面（オーバービューはメニューにまとめたので入れない。作業とリポジトリ系はブランチだけ。
// スマホには作業フォルダがないので、ブランチの履歴は GitHub から読む）
const MENU_TASK_KEYS: ViewType[] = ["kanban", "dashboard", "milestones", "gantt", "timeline", "routines"];

const SIDEBAR_COLLAPSED_KEY = "sidebar-collapsed";
// たたむボタンの矢印（サイドバーのある端へ向ける）
const HIDE_ARROW = { left: "◀", right: "▶", top: "▲", bottom: "▼" } as const;
// 「次からは起動時に表示しない」を選んだか（使う準備のダイアログ）
const SETUP_DONT_SHOW_KEY = "setup-dont-show";

// 作業 → ブランチ → 全体図 は、右へ行くほど一歩ずつ引いて見る画面。切り替えは寄る・引く動きにする
const ZOOM_LEVELS: ViewType[] = ["work", "branches", "overview"];

function zoomAnimation(from: ViewType, to: ViewType): string {
  const a = ZOOM_LEVELS.indexOf(from);
  const b = ZOOM_LEVELS.indexOf(to);
  if (a < 0 || b < 0 || a === b) return "";
  return b > a ? " zoom-out" : " zoom-in";
}

function App() {
  const gh = useGitHub();
  const localFolders = useLocalFolders();
  const display = useDisplaySettings();
  // スマホの画面（幅 639px 以下）か。操作の段を出す所は、ドックの上（PhoneFoot）にある
  const phone = usePhoneRoot();
  const [phoneSlot, setPhoneSlot] = useState<HTMLElement | null>(null);
  const phoneRef = useRef(phone);
  phoneRef.current = phone;
  // 重ねて出す詳細・ダイアログの上のホイールで、後ろの画面を動かさない
  useOverlayScrollGuard();
  // ローカルのプロジェクトで、読めなかったファイルを broken/ へ移したら知らせる。
  // 続けて移したときは、10 秒のあいだに移したものをまとめて出す（詳細設計 2.3・6-4 #358）
  const setStatus = gh.setStatus;
  useEffect(() => {
    const files: string[] = [];
    let timer: number | undefined;
    const off = listen<{ file: string; moved: string }>("local-broken", (e) => {
      if (!files.includes(e.payload.file)) files.push(e.payload.file);
      setStatus(brokenNotice(files));
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        files.length = 0;
      }, 10000);
    });
    return () => {
      window.clearTimeout(timer);
      off.then((f) => f()).catch(() => {});
    };
  }, [setStatus]);
  // WebView2 のダウンロード（日誌の PDF・メディアビューワーの PDF の保存）は、既定のダウンロードの一覧を出さないので、保存した場所をここに出す（6-17 #375）。
  // 印刷の窓から保存した PDF は、WebView2 が場所を渡さないので、場所なしで出す（6-28 #407）
  useEffect(() => {
    const off = listen<{ path: string; ok: boolean }>("download-done", (e) => {
      const { path, ok } = e.payload;
      setStatus(!ok ? tr("保存できませんでした: {e}", { e: path }) : path ? tr("{path} に保存しました", { path }) : tr("PDF を保存しました"));
    });
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, [setStatus]);
  // スマホはメニュー（ホーム）からはじめる
  const [view, setViewState] = useState<ViewType>(isMobile ? "menu" : "dashboard");
  // 画面を切り替える。動いた向きで動きの種類を変える: 作業 ⇄ ブランチ ⇄ 全体図 は奥行き（寄る・引く）、
  // ほかはサイドバーの並びの前後で、縦のサイドバーなら上下・横の帯（上・下に置いたとき、スマホの下のナビ）なら左右
  const viewRef = useRef(view);
  const sidebarPosRef = useRef(display.settings.sidebarPosition);
  sidebarPosRef.current = display.settings.sidebarPosition;
  // ローカルのプロジェクトで出さない画面（GitHub にしかないもの。4-7 #161）。通知などから開こうとしたら、オーバービューへ
  const hidden = hiddenViews(gh.isLocal);
  const hiddenRef = useRef(hidden);
  hiddenRef.current = hidden;
  const backViews = useRef<ViewType[]>([]);
  const goingBack = useRef(false);
  const setView = useCallback((target: ViewType) => {
    // スマホでは、オーバービューの小さな形がメニューの上にあり、「くわしく」で全部の中身の画面（insights）を開く（#212）
    const next: ViewType = hiddenRef.current.includes(target) ? (isMobile ? "menu" : "insights") : target;
    const from = viewRef.current;
    if (next === from) return;
    viewRef.current = next;
    // スマホの画面: 端末の戻るボタンで前の画面へ戻れるように覚える。ドックの画面を開いたら、そこからやり直す
    if (PHONE_DOCK.some((i) => i.key === next)) backViews.current = [];
    else if (!goingBack.current) backViews.current.push(from);
    const a = ZOOM_LEVELS.indexOf(from);
    const b = ZOOM_LEVELS.indexOf(next);
    const pos = sidebarPosRef.current;
    const horizontal = isMobile || pos === "top" || pos === "bottom";
    const order = (phoneRef.current ? PHONE_DOCK : isMobile ? MOBILE_NAV_ITEMS : ALL_NAV_ITEMS).map((item) => item.key);
    const dir = a >= 0 && b >= 0 ? (b > a ? "vt-out" : "vt-in") : stepDirection(order, from, next, horizontal ? "horizontal" : "vertical");
    withTransition(() => setViewState(next), ["vt-screen", dir]);
  }, []);
  useEffect(() => {
    setMotionEnabled(display.settings.motion === "normal");
  }, [display.settings.motion]);
  // ローカルのプロジェクトに切り替えたとき、出さない画面を開いていたら離れる
  useEffect(() => {
    if (hidden.includes(view)) setView(isMobile ? "menu" : "insights");
  }, [hidden, view, setView]);
  // スマホは画面ぜんたいが 1 枚でスクロールするので、画面を切り替えたら一番上から見せる（前の画面で下へ送った分が残らないように）
  useEffect(() => {
    if (isMobile) window.scrollTo(0, 0);
  }, [view]);
  // 上のバーの知らせ（「#43 完了」など）は、ほかの画面へ移ったら消す。移る操作そのものの知らせ（直前に出したもの）は残す（7-25）
  const statusAt = useRef(0);
  useEffect(() => {
    statusAt.current = Date.now();
  }, [gh.status]);
  useEffect(() => {
    if (!staysOnMove(gh.status) && Date.now() - statusAt.current > MOVE_GRACE) gh.setStatus("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view]);
  // 設定を開いたときに出すペインと区切り（「メンバーを招待する」・ログインとトークン・ボードの区画・ガントの色。設定を離れたら元に戻す）
  const [settingsPane, setSettingsPane] = useState<SettingsPane | null>(null);
  const [settingsSection, setSettingsSection] = useState<string | null>(null);
  // 設定を、決めた区分で開き直す（設定を開いたまま、アカウントのメニューから「ログインとトークン」を選んだときも）
  const [settingsNonce, setSettingsNonce] = useState(0);
  // リポジトリを追加（左上のリポジトリの一覧・設定 → 接続 から）
  const [addRepoOpen, setAddRepoOpen] = useState(false);
  const [repoSheet, setRepoSheet] = useState(false);
  // スマホの作るパネルの「くわしく」で、一覧の作る欄へ渡すもの
  const [taskDraft, setTaskDraft] = useState<TaskDraft | null>(null);
  useEffect(() => {
    if (view !== "settings") {
      setSettingsPane(null);
      setSettingsSection(null);
    }
  }, [view]);
  // git の操作は PC だけ。作業・ブランチ・全体図を開いているあいだは、状態をこまめに読み直す
  const folder = isMobile ? undefined : localFolders.folders[`${gh.owner}/${gh.repo}`];
  const repoView = view === "work" || view === "branches" || view === "overview" || view === "pulls";
  const git = useGit(folder, repoView);
  const {
    actions: gitActions,
    dialog: gitDialog,
    closeDialog: closeGitDialog,
    detail: commitDetail,
    closeDetail: closeCommitDetail,
    gitignoreOpen,
    closeGitignore,
  } = useGitActions(git, { owner: gh.owner, repo: gh.repo, login: gh.currentUser });
  // 右クリック・「⋯」のメニュー
  const [menu, setMenu] = useState<MenuSpec | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  // 使う準備（Git のインストール・コミットに使う名前）。setupVersion は、変わったら Git を確かめ直す合図
  const [setup, setSetup] = useState<{ status: GitSetupStatus; auto: boolean } | null>(null);
  const [setupVersion, setSetupVersion] = useState(0);
  const [commitDraft, setCommitDraft] = useState<CommitDraft>(EMPTY_DRAFT);
  // 作業をするの ③ を開く（empty があれば空コミットの印も変える。ないときは開くだけ）
  const [commitRequest, setCommitRequest] = useState<{ empty?: boolean } | null>(null);
  const clearCommitRequest = useCallback(() => setCommitRequest(null), []);

  // ブランチ画面・全体図の履歴（この PC の作業フォルダがあればその git から、なければ GitHub から読む）
  const historyView = view === "branches" || view === "overview";
  const historyReloadKey = git.status
    ? [git.status.head, git.status.branch, git.status.ahead, git.status.behind, git.opCount].join("|")
    : "";
  const hist = useHistory({ folder, owner: gh.owner, repo: gh.repo }, historyView, historyReloadKey);
  const byHash = useMemo(() => new Map((hist.history?.commits ?? []).map((c) => [c.hash, c])), [hist.history]);
  const branchEntries = useMemo(
    () => (hist.history ? listBranchEntries(hist.history, git.branches) : []),
    [hist.history, git.branches],
  );
  const homeOf = useMemo(() => homeBranches(byHash, branchEntries), [byHash, branchEntries]);
  // 見ているブランチ（ブランチ画面と全体図で共有）。未選択ならチェックアウト中、なければ既定のブランチ
  const [repoBranch, setRepoBranch] = useState<string | null>(null);
  const [focusCommit, setFocusCommit] = useState<string | null>(null);
  const clearFocusCommit = useCallback(() => setFocusCommit(null), []);
  const fallbackBranch = (branchEntries.find((e) => e.isCurrent) ?? branchEntries.find((e) => e.isDefault) ?? branchEntries[0])?.name ?? null;
  const selectedBranch = repoBranch && branchEntries.some((e) => e.name === repoBranch) ? repoBranch : fallbackBranch;
  // 今のブランチ（HEAD）の履歴にあるコミット（戻す・打ち消す・取り込むのメニューで使う）
  const headAncestors = useMemo(
    () => (hist.history?.head ? ancestors(byHash, hist.history.head) : new Set<string>()),
    [byHash, hist.history],
  );
  const historyIsLocal = hist.history?.source === "local";
  const openCommitMenu = (pos: { x: number; y: number }, c: GitCommit) =>
    setMenu({
      ...pos,
      title: tr("コミット {slice}", { slice: c.hash.slice(0, 7) }),
      items: gitActions.commitMenu(c, { local: historyIsLocal, inCurrent: headAncestors.has(c.hash) }),
    });
  const openBranchMenu = (pos: { x: number; y: number }, e: BranchEntry) =>
    setMenu({ ...pos, title: tr("ブランチ {name}", { name: e.name }), items: gitActions.branchMenu(e, historyIsLocal) });
  const openFileMenu = (pos: { x: number; y: number }, f: GitFileChange, conflict: boolean) =>
    setMenu({ ...pos, title: f.path, items: gitActions.fileMenu(f, conflict) });

  // 画面の切り替えの動き（同じ画面のあいだは変えない）
  const viewAnim = useRef<{ view: ViewType; anim: string }>({ view, anim: "" });
  if (viewAnim.current.view !== view) viewAnim.current = { view, anim: zoomAnimation(viewAnim.current.view, view) };
  const [sidebarCollapsed, setSidebarCollapsed] = useState(() => {
    try {
      return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "1";
    } catch {
      return false;
    }
  });
  // たたんだサイドバーを、画面の端にマウスを寄せたときだけ出す
  const [sidebarPeek, setSidebarPeek] = useState(false);
  const peekTimer = useRef(0);
  const showSidebar = useCallback(() => {
    window.clearTimeout(peekTimer.current);
    setSidebarPeek(true);
  }, []);
  const hideSidebarSoon = useCallback(() => {
    window.clearTimeout(peekTimer.current);
    peekTimer.current = window.setTimeout(() => setSidebarPeek(false), 350);
  }, []);
  const [showPalette, setShowPalette] = useState(false);
  const [filters, setFilters] = useState<LabelFilters>({});
  const [selectedIssue, setSelectedIssue] = useState<number | null>(null);
  // メンバーの今で人を押したとき、タスク一覧をその人の担当で開く（#246）
  const [assigneeRequest, setAssigneeRequest] = useState<{ login: string; at: number } | null>(null);
  // マイルストーンの「📊 ボードでタスクを足す」: ボードをそのマイルストーンで絞って開く
  const [boardFocus, setBoardFocus] = useState<{ milestone: number; nonce: number } | null>(null);
  // 🆘 を送った・送信待ちが変わった・送れたら、開いている詳細のコメントを読み直す
  const [commentsVersion, setCommentsVersion] = useState(0);
  // オフラインのあいだの変更（送信待ち）。送信待ちが変わったら手元の写しで、送れたら GitHub から読み直す
  const offline = useOffline(gh.owner, gh.repo, gh.connected, {
    onChanged: () => {
      setCommentsVersion((v) => v + 1);
      return gh.reloadCached();
    },
    onSynced: () => {
      setCommentsVersion((v) => v + 1);
      return gh.loadAll();
    },
    // 仮の番号の Issue を開いていたら、GitHub に作られた番号に切り替える
    onCreated: (temp, real) => setSelectedIssue((cur) => (cur === temp ? real : cur)),
  });
  // 仲間の変更を読み直す（#269）: 1 分ごとと、窓に戻ってきたとき。窓に戻ったときは、ラベルとマイルストーンも
  useRemoteRefresh({
    enabled: gh.connected && !!gh.owner && !!gh.repo,
    onRefresh: gh.refreshRemote,
    onFocus: () => {
      void gh.loadLabels();
      void gh.loadMilestones();
      void gh.loadSettingsFor("names");
    },
  });
  // コマンド（lifemanager）が変えることのある、この PC のプロジェクトの一覧と作業フォルダ・開いた画面の設定（7-40）
  const reloadPlaces = () => {
    if (isMobile) return;
    void gh.loadProjects();
    void localFolders.reload();
  };
  useOutsideChanges(view, (why) => {
    reloadPlaces();
    if (why === "moved" || view === "routines") void gh.loadSettingsFor(view);
  });
  const [showConflicts, setShowConflicts] = useState(false);
  const openConflicts = useCallback(() => setShowConflicts(true), []);
  const closeConflicts = useCallback(() => setShowConflicts(false), []);
  const syncIndicator = (
    <SyncIndicator
      status={offline.status}
      syncing={offline.syncing}
      stopped={offline.stopped}
      onSync={offline.sync}
      onOpenConflicts={openConflicts}
    />
  );
  // 作業タブで選べるのは、GitHub の番号がある Issue だけ（コミットのメッセージに番号を入れるため）
  const workIssues = useMemo(() => gh.issues.filter((i) => !isTemporary(i.number)), [gh.issues]);
  // 送れなかった仮の Issue の「もう一度」「やめる」（カード・付箋から）
  const { retrySending, discardSending } = gh;
  const sendingActions = useMemo(
    () => ({ retry: (n: number) => void retrySending(n), discard: discardSending }),
    [retrySending, discardSending],
  );
  // 番号で Issue を引く（カードに親の題名を出すなど）
  // コメントの欄の @ の候補。ローカルのプロジェクトは、呼んでも知らせが届かないので出さない
  const mentionPeople = useMemo(
    () => (gh.isLocal ? [] : gh.collaborators.filter((c) => c.login.toLowerCase() !== gh.currentUser.toLowerCase())),
    [gh.isLocal, gh.collaborators, gh.currentUser],
  );
  const issueIndex = useMemo<IssueIndex>(() => {
    const byNumber = new Map<number, GitHubIssue>();
    for (const i of gh.closedIssues) byNumber.set(i.number, i);
    for (const i of gh.issues) byNumber.set(i.number, i);
    return { owner: gh.owner, repo: gh.repo, find: (n) => byNumber.get(n) };
  }, [gh.issues, gh.closedIssues, gh.owner, gh.repo]);
  // 詳細の中で子を開いたとき、その子がまだ一覧にない（読み込んだあとに GitHub で作られたなど）なら、渡された中身で開く
  const [openedFallback, setOpenedFallback] = useState<GitHubIssue | null>(null);
  const openIssue = useCallback((n: number, fallback?: GitHubIssue) => {
    setOpenedFallback(fallback ?? null);
    setSelectedIssue(n);
  }, []);

  // 一覧のカード（か表の行）から詳細を開く・閉じる: カードがふくらんで詳細になり、閉じると元の場所へ戻る（奥行き）
  const issueSource = (n: number) => document.querySelector<HTMLElement>(`.issue-card[data-issue="${n}"], .task-row[data-issue="${n}"]`);
  const openIssueFromList = useCallback((n: number) => {
    const source = issueSource(n);
    if (!source || !motionOn()) {
      setSelectedIssue(n);
      return;
    }
    source.style.viewTransitionName = "issue-detail";
    withTransition(() => {
      source.style.viewTransitionName = "";
      setSelectedIssue(n);
    }, ["vt-detail"]);
  }, []);
  const closeIssueDetail = useCallback((n: number | null) => {
    let target: HTMLElement | null = null;
    withTransition(() => {
      setSelectedIssue(null);
      target = n === null ? null : issueSource(n);
      if (target) target.style.viewTransitionName = "issue-detail";
    }, ["vt-detail"]).then(() => {
      if (target) target.style.viewTransitionName = "";
    });
  }, []);

  // タスク（PC で窓が広く、カードのとき）: 左に一覧、右に選んだタスクの詳細。選んだタスクは、リポジトリごとに覚える
  const wideEnough = useMediaQuery("(min-width: 1100px)");
  const [taskSplit, setTaskSplit] = useState(false);
  const taskSelectedKey = `task-selected:${gh.owner}/${gh.repo}`;
  const [taskSelected, setTaskSelected] = useState<number | null>(null);
  useEffect(() => {
    try {
      const saved = localStorage.getItem(taskSelectedKey);
      setTaskSelected(saved ? Number(saved) : null);
    } catch {
      setTaskSelected(null);
    }
  }, [taskSelectedKey]);
  const selectTask = useCallback((n: number | null) => {
    setTaskSelected(n);
    try {
      if (n === null) localStorage.removeItem(taskSelectedKey);
      else localStorage.setItem(taskSelectedKey, String(n));
    } catch {
      // 覚えられなくても、今は右に出せる
    }
  }, [taskSelectedKey]);
  const openTask = useCallback((n: number, fallback?: GitHubIssue) => {
    setOpenedFallback(fallback ?? null);
    selectTask(n);
  }, [selectTask]);
  const subIssueApi = { list: gh.listSubIssues, create: gh.createSubIssue, add: gh.addSubIssue, remove: gh.removeSubIssue };
  // Issue の変更の履歴から開いたコミット（手元にまだないこともあるので、GitHub から読む）
  const [timelineCommit, setTimelineCommit] = useState<GitCommit | null>(null);
  const showTimelineCommit = useCallback((hash: string, actor: string, date: string) => {
    setTimelineCommit({ hash, parents: [], author: actor, date, subject: "" });
  }, []);
  const [initializing, setInitializing] = useState(true);
  // セットアップの途中で閉じた → 前のプロジェクトは開かず、セットアップの続きから
  const [resumeSetup, setResumeSetup] = useState(false);
  // はじめて起動したとき、ログインの前に見た目を選ぶ（選んだら、セットアップの手順の 1. に「見た目」を出し、押すと選び直せる）
  const [themeFirst, setThemeFirst] = useState(needsThemeChoice);
  const [lookChosen, setLookChosen] = useState(false);
  const previewTheme = useCallback((t: Theme) => applyTheme(t), []);
  // 別のアカウントを足しているところ（足す前のアカウントの名前。やめたら、そのアカウントに戻る）
  const [addingAccount, setAddingAccount] = useState<string | null>(null);
  // アカウントがないままローカルのプロジェクトを開いていて、ログインの画面を出しているところ（そのプロジェクトの名前。何もしまっていないので、やめればそのまま戻る。7-21）
  const [loginFromLocal, setLoginFromLocal] = useState<string | null>(null);
  // 選ぶ画面。アカウントは、起動したとき（この PC にアカウントが 2 つ以上）と、左下のメニュー・リポジトリを選ぶ画面の右上から
  const [accountPicker, setAccountPicker] = useState<"startup" | "menu" | null>(null);
  const [repoPickerOpen, setRepoPickerOpen] = useState(false);
  // 競合（コンフリクト）の知らせ。同じ競合では 1 回だけ出す（競合がなくなったら、次の競合でまた出す）
  const [conflictNotice, setConflictNotice] = useState(false);
  const toldConflict = useRef<string | null>(null);
  const [updateAvailable, setUpdateAvailable] = useState<{ version: string; body: string } | null>(null);
  const [updating, setUpdating] = useState(false);
  // 上の通知の「後で」（設定 → その他 の バージョン には出したまま）
  const [updateBannerHidden, setUpdateBannerHidden] = useState(false);
  // マイルストーンの最後のタスクを完了にしたら（どの画面からでも）、大きく祝う
  useMilestoneClear(`${gh.owner}/${gh.repo}`, gh.milestones, gh.issues, gh.closedIssues, gh.estimateUnit, gh.connected && !initializing);

  // アップデートチェック（起動したときと、設定 → その他 の「新しいバージョンを確かめる」）
  const checkForUpdate = useCallback(async (): Promise<UpdateCheck> => {
    try {
      const update = await check();
      if (update) {
        setUpdateAvailable({ version: update.version, body: update.body || "" });
        return "available";
      }
      return "latest";
    } catch {
      // 起動したときの失敗は知らせない（設定から確かめたときだけ出す）
      return "error";
    }
  }, []);

  // アップデート実行
  const performUpdate = useCallback(async () => {
    try {
      setUpdating(true);
      const update = await check();
      if (update) {
        await update.downloadAndInstall();
        await relaunch();
      }
    } catch (e) {
      gh.setStatus(tr("アップデートエラー: ") + e);
      setUpdating(false);
    }
  }, []);

  // スマホの戻るボタン（#202）: 開いているものから閉じる → 画面ならメニューへ → メニューなら「もう一度押すと終わります」
  const [exitHint, setExitHint] = useState(false);
  const connectedRef = useRef(gh.connected);
  connectedRef.current = gh.connected;
  useEffect(() => {
    if (!isMobile) return;
    let listener: PluginListener | null = null;
    let disposed = false;
    let lastPress = 0;
    let hintTimer = 0;
    const onBack = () => {
      if (closeTopLayer()) return;
      if (connectedRef.current && viewRef.current !== "menu") {
        goingBack.current = true;
        setView((phoneRef.current && backViews.current.pop()) || "menu");
        goingBack.current = false;
        return;
      }
      const now = Date.now();
      if (now - lastPress < 2000) {
        void exit(0);
        return;
      }
      lastPress = now;
      setExitHint(true);
      window.clearTimeout(hintTimer);
      hintTimer = window.setTimeout(() => setExitHint(false), 2000);
    };
    // 確認用ページ（開発のとき）で、戻るボタンを押したこと・画面を開いたことにできるように
    if (import.meta.env.DEV) Object.assign(window, { __lmBack: onBack, __lmGo: setView });
    onBackButtonPress(onBack)
      .then((l) => {
        if (disposed) void l.unregister();
        else listener = l;
      })
      .catch(() => {
        // 戻るボタンを受け取れない（PC など）
      });
    return () => {
      disposed = true;
      window.clearTimeout(hintTimer);
      void listener?.unregister();
    };
  }, [setView]);

  // 起動時: トークン読み込み + 通知パーミッション要求 + アップデートチェック
  useEffect(() => {
    async function init() {
      if (isSetupPending()) {
        // セットアップの途中で閉じた（別のアカウントでログインし直したところかもしれない）→ 続きから
        setResumeSetup(true);
      } else {
        try {
          await gh.loadToken();
          // この PC にアカウントが 2 つ以上ある（学校の PC などを何人かで使う）→ だれが使うかを選んでから
          if ((await listAccounts().catch(() => [])).length > 0) setAccountPicker("startup");
        } catch {
          // トークン未設定 → セットアップ画面を表示
        }
      }
      // Android 13+ 通知パーミッション
      try {
        const granted = await isPermissionGranted();
        if (!granted) await requestPermission();
      } catch {
        // デスクトップでは不要
      }
      // ウィンドウタイトルにバージョン表示
      try {
        const ver = await invoke("get_app_version") as string;
        await getCurrentWindow().setTitle(`Life Manager v${ver}`);
      } catch {}
      setInitializing(false);
      // バックグラウンドでアップデートチェック
      checkForUpdate();
    }
    init();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // F1 で、今の画面のマニュアルの章を開く（#235）
  useEffect(() => {
    if (isMobile) return;
    function onKey(e: KeyboardEvent) {
      if (e.key !== "F1") return;
      e.preventDefault();
      void openManual(manualSection(view));
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [view]);

  // Ctrl+K でコマンドパレット
  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key === "k") {
        e.preventDefault();
        setShowPalette((prev) => !prev);
      }
      // Ctrl+B でサイドバーをたたむ・固定する
      if ((e.ctrlKey || e.metaKey) && (e.key === "b" || e.key === "B")) {
        e.preventDefault();
        toggleSidebar();
      }
      if (isEscape(e)) {
        setShowPalette(false);
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // 最初のセットアップ: ログイン（またはトークン）はもう済んでいる。使うリポジトリをプロジェクトにして、つなぐ
  // （トークンはプロジェクト専用には入れない。いつものトークンを使う）
  async function handleSetupDone(owner: string, repo: string, inviteNext = false, folder?: string) {
    await gh.setRepoConfig(owner, repo);
    await gh.addProject(owner, repo, `${owner}/${repo}`);
    // 新しく作って、この PC にクローンしたとき
    if (folder) await localFolders.setFolder(owner, repo, folder);
    // 別のアカウントを足したとき・ローカルのプロジェクトからログインしたときは、前のデータを捨てて読み直す
    if (addingAccount || loginFromLocal) await gh.reloadAccount();
    else await gh.loadToken();
    markSetupPending(false);
    setResumeSetup(false);
    setAddingAccount(null);
    setLoginFromLocal(null);
    // 「はじめて、メンバーを招待する」なら 設定 → 接続 を開く
    if (inviteNext) setSettingsPane("connection");
    setView(inviteNext ? "settings" : isMobile ? "menu" : "dashboard");
  }

  // GitHub なしで使う（ローカルのプロジェクトを作った・開いた。1.1）: もう一覧に入り、開くプロジェクトになっている。
  // セットアップからは、トークンなしで開く（load_token は、ローカルのプロジェクトならトークンを求めない）
  async function handleLocalDone(project: Project) {
    if (project.path) await localFolders.setFolder(project.owner, project.repo, project.path);
    if (gh.connected) {
      // リポジトリを追加から: 一覧を読み直して、切り替える
      await gh.loadProjects();
      await handleSwitchProject(project.owner, project.repo);
    } else {
      await gh.loadToken();
    }
    markSetupPending(false);
    setResumeSetup(false);
    setAddingAccount(null);
    setView("dashboard");
  }

  // --- アカウントの切り替え ---

  // 今のアカウントを切り替えた・戻したあと: 開いていた詳細を閉じ、そのアカウントのリポジトリを読み直す
  async function afterAccountChange(message: string) {
    setSelectedIssue(null);
    markSetupPending(false);
    setResumeSetup(false);
    setAddingAccount(null);
    setLoginFromLocal(null);
    await gh.reloadAccount();
    gh.setStatus(message);
  }

  // 送っていない変更があるあいだは切り替えない（前のアカウントの変更を、次のアカウントで送ってしまわないように）
  const accountSwitchBlocked = offline.status.pending.length > 0
    ? tr("まだ GitHub に送っていない変更が {length} 件あります。送ってから切り替えてください", { length: offline.status.pending.length })
    : undefined;

  async function handleSwitchAccount(target: string, currentAvatar?: string | null) {
    try {
      const from = await currentAccount(gh.isLocal, gh.currentUser);
      // アカウントがない（ローカルのプロジェクトだけを使っている）ときは、しまうものがない
      if (from === null) {
        await handleRestoreAccount(target);
        return;
      }
      await switchAccount(from, currentAvatar, target);
      await afterAccountChange(
        phone
          ? tr("{target} に切り替えました（{from} には、設定 → アカウント から戻れます）", { target, from })
          : tr("{target} に切り替えました（{from} は左下のメニューから戻れます）", { target, from }),
      );
    } catch (e) {
      gh.setStatus(tr("切り替えられませんでした: {e}", { e }));
    }
  }

  // 別のアカウントを足す: 今のアカウントをしまって、ログインの画面へ（アカウントがなければ、しまわずにログインの画面へ）
  async function handleAddAccount(currentAvatar?: string | null) {
    try {
      const from = await currentAccount(gh.isLocal, gh.currentUser);
      if (from === null) {
        setSelectedIssue(null);
        setLoginFromLocal(gh.projects.find((p) => p.owner === gh.owner && p.repo === gh.repo)?.name || gh.repo);
        return;
      }
      await stashAccount(from, currentAvatar);
      setSelectedIssue(null);
      setAddingAccount(from);
    } catch (e) {
      gh.setStatus(tr("アカウントを足せませんでした: {e}", { e }));
    }
  }

  // ログインの画面から、しまってあるアカウントに戻る（足すのをやめた・ほかのアカウントで続ける）
  async function handleRestoreAccount(login: string) {
    await restoreAccount(login);
    try {
      sessionStorage.removeItem(SIGNED_OUT_STORE);
    } catch {
      // 知らせの印が残っても、使うのに困らない
    }
    await afterAccountChange(tr("{login} に戻りました", { login }));
  }

  // ログインできた: 前にこの PC で使っていたアカウントなら、そのリポジトリの一覧に戻して、セットアップを飛ばす
  async function handleLoggedIn(report: TokenReport): Promise<boolean> {
    const restored = await adoptLogin(report.login);
    if (!restored) return false;
    const same = addingAccount && addingAccount.toLowerCase() === report.login.toLowerCase();
    await afterAccountChange(
      same
        ? tr("{login} のままでした。別のアカウントを足すときは、ブラウザの GitHub を切り替えてからログインしてください", { login: report.login })
        : tr("{login} でログインしました", { login: report.login }),
    );
    return true;
  }

  async function handleForgetAccount(login: string) {
    await forgetAccount(login);
    gh.setStatus(tr("{login} を{THIS_DEVICE}から外しました", { login, THIS_DEVICE }));
  }

  // ログアウト: 今のアカウントだけ。ほかにしまってあるアカウントがあれば、そちらに切り替える
  async function handleSignOut() {
    const others = await listAccounts().catch(() => []);
    const from = (await gh.signOut()) ?? gh.currentUser;
    if (others.length > 0) {
      await handleRestoreAccount(others[0].login);
      gh.setStatus(tr("{from} からログアウトしました。{login} に切り替えました", { from, login: others[0].login }));
    }
  }

  useEffect(() => {
    const st = git.status;
    if (!folder || !st) return;
    if (!st.conflicted) {
      toldConflict.current = null;
      return;
    }
    const key = `${folder}|${st.operation ?? "-"}|${st.head ?? ""}`;
    if (toldConflict.current === key) return;
    toldConflict.current = key;
    setConflictNotice(true);
  }, [folder, git.status]);

  // 設定を、決めた区分（と区切り）で開く
  function openSettings(pane: SettingsPane, section?: string) {
    setSettingsPane(pane);
    setSettingsSection(section ?? null);
    setSettingsNonce((n) => n + 1);
    setView("settings");
  }
  // アカウントのメニューの「ログインとトークン」・トークンの期限の通知: 設定 → トークン を開く
  function openTokens() {
    openSettings("tokens");
  }

  async function handleSwitchProject(projOwner: string, projRepo: string) {
    await gh.switchProject(projOwner, projRepo);
  }

  // プルリク: 見ているプルリク（作業タブから開けるよう、ここで持つ）と、作業タブからの「プルリクを作る」
  const [pullSelected, setPullSelected] = useState<number | null>(null);
  const [pullCreate, setPullCreate] = useState<{ head: string | null; issue: number | null } | null>(null);
  const clearPullCreate = useCallback(() => setPullCreate(null), []);
  const openPull = useCallback((n: number) => {
    setPullSelected(n);
    setView("pulls");
  }, [setView]);
  // 🔍 で打った番号を開く（閉じたタスクも。タスクになければプルリク）。本当にないときだけ「見つかりません」と出す（7-25）
  const openNumber = async (n: number) => {
    try {
      const issue = await gh.findIssue(n);
      if (issue) {
        openIssue(n, issue);
        return;
      }
      if (!gh.isLocal) {
        try {
          await pullDetail(gh.owner, gh.repo, n);
          openPull(n);
          return;
        } catch (e) {
          if (!isMissing(e)) throw e;
        }
      }
      gh.setStatus(tr("#{num} が見つかりません", { num: n }));
    } catch (e) {
      gh.setStatus(tr("エラー: ") + e);
    }
  };
  const createPull = useCallback((head: string | null, issue: number | null) => {
    setPullCreate({ head, issue });
    setView("pulls");
  }, [setView]);
  // リポジトリの画面（PC）では上のバーに知らせを出さないので、タスクを変えられなかったときは、git の操作と同じ右下の知らせに出す（7-34）
  const shown = <A extends unknown[]>(write: (...args: A) => Promise<WriteFailure>) => async (...args: A) => {
    const why = await write(...args);
    if (why !== null && !isMobile && repoView && git.status) git.notify("error", why);
    return why;
  };
  const closeIssue = shown(gh.closeIssue);
  const reopenIssue = shown(gh.reopenIssue);
  const changeIssueStatus = shown(gh.changeIssueStatus);
  const updateIssue = shown(gh.updateIssue);
  // 作業を始める（作業タブの ① で選んだとき）: 自分が担当でなければ自分を担当にし、状態を「進行中」にする（ボードと合わせる）
  const startWork = async (n: number) => {
    const issue = gh.issues.find((i) => i.number === n);
    if (!issue) return;
    if (gh.currentUser && !issue.assignees?.some((a) => a.login === gh.currentUser)) await gh.assignToMe(n);
    if (!issue.labels.some((l) => l.name === "状態:進行中")) await changeIssueStatus(n, "状態:進行中");
  };
  // Actions: 解決する順の山（サイドバーの 🔴・🟠 の数のため、画面を開いていなくても読む）と、プルリクのチェックから開く実行
  const actions = useActions(gh.owner, gh.repo, gh.connected && !gh.isLocal && !isMobile, view === "actions", gh.currentUser);
  // ヒストリー: チームの動きと「あなたがすること」（サイドバーの数のため、画面を開いていなくても読む）
  // 送っている途中の仮の Issue（まだ番号がない）は、期限の知らせなどに入れない
  const sentIssues = useMemo(() => gh.issues.filter((i) => !isSending(i.number)), [gh.issues]);
  // スマホでは、ヒストリーを開いているあいだだけ GitHub を読む（裏では読まない。電池と通信のため）
  // スマホは、ヒストリーとメニュー（「あなたがすること」の数を出す）を開いているときだけ読む
  const activity = useActivity(gh.owner, gh.repo, gh.currentUser, gh.connected && !gh.isLocal && (!isMobile || view === "activity" || view === "menu" || view === "insights"), view === "activity", sentIssues, actions.stack);
  // スマホのメニューの「マイルストーン」の札に出す、いちばん近い開いたマイルストーン
  const nearestMilestone = useMemo(
    () => [...gh.milestones].filter((m) => m.state !== "closed").sort((a, b) => (a.due_on ?? "9999").localeCompare(b.due_on ?? "9999"))[0],
    [gh.milestones],
  );
  // 下の帯で光らせる項目（下の帯にない画面は、メニューから開いたので「メニュー」）
  const dockItems = phone ? PHONE_DOCK : MOBILE_NAV_ITEMS;
  const navActive: ViewType = dockItems.some((i) => i.key === view) ? view : "menu";
  const [actionsFocus, setActionsFocus] = useState<{ runId: number; jobId?: number | null } | null>(null);
  const clearActionsFocus = useCallback(() => setActionsFocus(null), []);
  const openRun = useCallback((runId: number, jobId?: number | null) => {
    setActionsFocus({ runId, jobId });
    setView("actions");
  }, [setView]);
  // 通知（🔔 のりれきと、アプリの窓の外の 通知の窓）。「開く」で、その Issue・プルリク・Actions・画面へ
  const [noticesOpen, setNoticesOpen] = useState(false);
  const closeNotices = useCallback(() => setNoticesOpen(false), []);
  const [startWith, setStartWith] = useState<StartWith | null>(null);
  const clearStart = useCallback(() => setStartWith(null), []);
  // 詳細を開けなかった時に、あとで開いた時まで持ち越さない
  useEffect(() => {
    if (!startWith) return;
    const t = window.setTimeout(clearStart, 5000);
    return () => window.clearTimeout(t);
  }, [startWith, clearStart]);
  const openNotice = useCallback((n: Notice, act: boolean) => {
    setNoticesOpen(false);
    // ほかのリポジトリの知らせなら、そのリポジトリに切り替えて、ヒストリー（あなたがすること）を出す
    if (n.repo && n.repo !== `${gh.owner}/${gh.repo}`) {
      const [o, r] = n.repo.split("/");
      if (gh.projects.some((p) => p.owner === o && p.repo === r)) {
        void gh.switchProject(o, r).then(() => setView("activity"));
      }
      return;
    }
    const t = n.target;
    if (!t) return;
    if (t.kind === "run") openRun(t.runId);
    else if (t.kind === "view") {
      const next = t.view;
      if (ALL_NAV_ITEMS.some((item) => item.key === next)) setView(next as ViewType);
    } else {
      if (act && noticeAction(n)) setStartWith({ number: t.number, what: n.kind === "review" ? "review" : "reply", to: n.who });
      if (t.kind === "pull") openPull(t.number);
      else openIssue(t.number);
    }
  }, [gh, openIssue, openPull, openRun, setView]);
  const notices = useNotices({
    repo: gh.owner ? `${gh.owner}/${gh.repo}` : "",
    me: gh.currentUser,
    // ヒストリーを読めてから（読む前の「あなたがすること」は、期限などだけ）
    todos: activity.feed ? activity.all : null,
    shown: activity.todos.length,
    pullsSettled: activity.pullsSettled,
    enabled: gh.connected && !isMobile && !initializing,
    corner: display.settings.noticeCorner,
    muted: display.settings.mutedNotices,
    quiet: display.settings.quietTime,
    onOpen: openNotice,
    avatarOf: (login) => gh.collaborators.find((c) => c.login.toLowerCase() === login.toLowerCase())?.avatar_url,
    onOpenHistory: () => setNoticesOpen(true),
  });
  const { clearDot: clearNoticeDot, clearToasts: clearNoticeToasts } = notices;
  // りれきを開いたら、🔔 の点を消し（未読の数は持たない）、アプリの中に出している知らせを片付ける
  useEffect(() => {
    if (!noticesOpen) return;
    clearNoticeDot();
    clearNoticeToasts();
  }, [noticesOpen, clearNoticeDot, clearNoticeToasts]);
  // × を押したとき、インジケーターに残すか（PC だけ。設定 → 通知）
  useEffect(() => {
    if (!isMobile) invoke("set_close_to_tray", { on: display.settings.closeToTray }).catch(() => {});
  }, [display.settings.closeToTray]);
  // 🆘 助けを求める（Issue の詳細・作業タブから）。いっしょに送れるものは、開いたときのもの
  const [helpFor, setHelpFor] = useState<{ number: number; title: string; context: HelpContext } | null>(null);
  const askHelp = useCallback(async (issue: { number: number; title: string }) => {
    // 作業の画面を開いていないと、git のようすが古いことがあるので読み直す
    const st = folder && !isMobile ? await gitApi.readStatus(folder).catch(() => git.status) : null;
    const failure = lastGitFailure();
    setHelpFor({
      number: issue.number,
      title: issue.title,
      context: {
        branch: st?.branch ? { name: st.branch, changes: st.files.length } : undefined,
        failure: failure ? { command: failure.command, message: failure.message } : undefined,
        conflicts: st?.files.filter((f) => f.staged === "U").map((f) => f.path),
      },
    });
  }, [folder, git.status]);
  // プルリクの競合を、この PC の作業フォルダで直す: 最新を取ってきて、そのブランチで入れる先を取り込む → 作業タブの「競合を直す」へ
  const fixPullLocally = useCallback(async (p: PullDetail) => {
    const st = git.status;
    if (!st) return;
    if (st.files.length > 0 || st.operation) {
      git.notify("error", tr("作業中の変更（または途中の操作）があります。先にコミットするか、退避してから、もう一度「この PC で直す」を押します"));
      setView("work");
      return;
    }
    const fetched = await git.exec(tr("フェッチしています"), gitApi.fetch, tr("GitHub の最新を取ってきました"));
    if (!fetched.ok) return;
    if (st.branch !== p.head) {
      const switched = await git.exec(tr("切り替えています"), (path) => gitApi.switchBranch(path, p.head, false), tr("{head} に切り替えました", { head: p.head }));
      if (!switched.ok) return;
    }
    await git.exec(tr("取り込んでいます"), (path) => gitApi.pull(path), tr("{head} を GitHub の最新にしました", { head: p.head }), { quiet: true });
    await git.exec(tr("取り込んでいます"), (path) => gitApi.merge(path, `origin/${p.base}`), tr("origin/{base} を {head} に取り込みました（競合はありませんでした）", { base: p.base, head: p.head }));
    setView("work");
  }, [git, setView]);

  // 別のリポジトリに切り替えたら、コミット欄の書きかけや見ていたブランチは持ち越さない
  useEffect(() => {
    setCommitDraft(EMPTY_DRAFT);
    setRepoBranch(null);
    setFocusCommit(null);
    setPullSelected(null);
    setPullCreate(null);
    setActionsFocus(null);
  }, [gh.owner, gh.repo]);

  // 全体図の点をクリック: そのコミットを積み重ねてきたブランチのページで、そのコミットへ寄る
  const openCommit = useCallback(
    (hash: string) => {
      setRepoBranch(homeOf.get(hash) ?? fallbackBranch);
      setFocusCommit(hash);
      setView("branches");
    },
    [homeOf, fallbackBranch],
  );

  // −／＋ キーと Ctrl＋ホイールで、作業 ⇄ ブランチ ⇄ 全体図 を一段ずつ引いたり寄ったりする
  useEffect(() => {
    const level = ZOOM_LEVELS.indexOf(view);
    if (level < 0) return;
    const step = (dir: number) => {
      const next = ZOOM_LEVELS[level + dir];
      // スマホ版には作業タブがない
      if (next && !(next === "work" && isMobile)) setView(next);
    };
    function onKeyDown(e: KeyboardEvent) {
      const t = e.target as HTMLElement;
      if (e.ctrlKey || e.metaKey || e.altKey || t.closest?.("input, textarea, select, [contenteditable]")) return;
      if (e.key === "-") { e.preventDefault(); step(1); }
      else if (e.key === "+" || e.key === "=") { e.preventDefault(); step(-1); }
    }
    let lastWheel = 0;
    function onWheel(e: WheelEvent) {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const now = Date.now();
      if (now - lastWheel < 450) return;
      lastWheel = now;
      step(e.deltaY > 0 ? 1 : -1);
    }
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("wheel", onWheel);
    };
  }, [view]);

  // 起動したら（PC のみ）、Git が入っているか・コミットに使う名前が決まっているかを確かめ、足りなければ案内する
  const setupChecked = useRef(false);
  useEffect(() => {
    if (isMobile || !gh.connected || setupChecked.current) return;
    setupChecked.current = true;
    let dontShow = false;
    try {
      dontShow = localStorage.getItem(SETUP_DONT_SHOW_KEY) === "1";
    } catch {
      // 読めなければ案内する
    }
    if (dontShow) return;
    readSetupStatus()
      .then((status) => {
        if (!status.git || !status.user_name || !status.user_email) setSetup({ status, auto: true });
      })
      .catch((e) => console.error("使う準備を確かめられませんでした:", e));
  }, [gh.connected]);

  const openSetup = useCallback(() => {
    readSetupStatus()
      .then((status) => setSetup({ status, auto: false }))
      .catch((e) => git.notify("error", String(e)));
  }, [git.notify]);

  function closeSetup(dontShow: boolean) {
    if (dontShow) {
      try {
        localStorage.setItem(SETUP_DONT_SHOW_KEY, "1");
      } catch {
        // 保存できなくても閉じる
      }
    }
    setSetup(null);
  }

  // Git を入れた・名前を決めたあとは、Git の有無と作業フォルダの状態を読み直す
  function handleSetupChanged() {
    setSetupVersion((v) => v + 1);
    git.refresh();
  }

  // ツールバーの「コミット…」「空コミット…」: 作業タブを開いてコミット欄に移る
  function handleOpenCommit(empty: boolean) {
    setView("work");
    setCommitRequest({ empty });
  }

  function toggleSidebar() {
    setSidebarPeek(false);
    setSidebarCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(SIDEBAR_COLLAPSED_KEY, next ? "1" : "0");
      } catch {
        // 保存できなくても表示は切り替わる
      }
      return next;
    });
  }

  function renderNavItem(item: NavItem) {
    if (hidden.includes(item.key)) return null;
    // 作業には、作業中の変更があるファイルの数を出す（競合しているあいだは ⚠ を出す）
    const count = item.key === "work" ? git.status?.files.length ?? 0 : 0;
    const conflicted = item.key === "work" && !!git.status?.conflicted;
    // Actions には、すぐ直す・早めに直すものの数。ヒストリーには、あなたがすることの数
    const urgent = item.key === "actions" ? actions.urgent : 0;
    const todo = item.key === "activity" ? activity.todos.length : 0;
    return (
      <button
        key={item.key}
        className={`sidebar-item ${view === item.key ? "active" : ""}`}
        data-view={item.key}
        onClick={() => {
          setView(item.key);
          setSidebarPeek(false);
        }}
        title={
          conflicted
            ? tr("{label}（競合しています）", { label: item.label })
            : count > 0
              ? tr("{label}（作業中の変更 {count}）", { label: item.label, count })
              : urgent > 0
                ? tr("{label}（すぐ・早めに直すもの {urgent}）", { label: item.label, urgent })
                : todo > 0
                  ? tr("{label}（あなたがすること {todo}）", { label: item.label, todo })
                  : item.label
        }
      >
        {/* 選んでいる画面の印（画面を切り替えると、次の画面の印まですべって移る） */}
        {view === item.key && <span className="sidebar-active-bg" aria-hidden="true" />}
        <span className="sidebar-icon">{item.icon}</span>
        <span className="sidebar-label">{item.label}</span>
        {conflicted ? <span className="sidebar-conflict">{tr("⚠ 競合")}</span> : count > 0 && <span className="sidebar-count">{count}</span>}
        {urgent > 0 && <span className="sidebar-alert">{urgent}</span>}
        {todo > 0 && <span className="sidebar-todo">{todo}</span>}
      </button>
    );
  }

  const stateOrder = (gh.boardConfig?.columns ?? DEFAULT_COLUMNS).map((c) => c.key);
  const openTodo = (t: Todo["target"]) => (t.kind === "run" ? openRun(t.runId) : t.kind === "pull" ? openPull(t.number) : openIssue(t.number));
  const projectLabel = gh.projects.find((p) => p.owner === gh.owner && p.repo === gh.repo)?.name || projectName(gh.owner, gh.repo);
  const currentLabel = ALL_NAV_ITEMS.find((item) => item.key === view)?.label ?? "";
  // GitHub に書いている数（上のバーの「送っています N」）
  const sendingCount = useSendingCount();
  // 作業タブで取り組んでいる Issue（上のバーの 🆘 助けを求める）
  const workIssueNumber = view === "work" ? loadWorkIssue(gh.owner, gh.repo, gh.currentUser) : null;
  const workIssue = workIssueNumber !== null ? gh.issues.find((i) => i.number === workIssueNumber) ?? null : null;

  // 左上のリポジトリ（押すと一覧。切り替え・この PC のフォルダ・一覧から外す・リポジトリを追加）
  const projectSelect = (
    <RepoSwitcher
      login={gh.currentUser}
      projects={gh.projects}
      owner={gh.owner}
      repo={gh.repo}
      folders={localFolders.folders}
      onSwitch={handleSwitchProject}
      onRemove={gh.removeProject}
      onSetFolder={localFolders.setFolder}
      onAdd={() => setAddRepoOpen(true)}
      onOpenPicker={isMobile ? undefined : () => {
        reloadPlaces();
        setRepoPickerOpen(true);
      }}
    />
  );

  // 初期化中
  if (initializing) {
    return (
      <main className="app" style={{ display: "flex", justifyContent: "center", alignItems: "center", minHeight: "100vh" }}>
        <p style={{ color: "var(--text-muted)" }}>{tr("読み込み中...")}</p>
      </main>
    );
  }

  // 未接続・セットアップの途中 → セットアップ画面
  if (!gh.connected || resumeSetup || addingAccount || loginFromLocal) {
    if (themeFirst && !addingAccount && !loginFromLocal) {
      return (
        <ThemePicker
          initial={display.settings.theme}
          onPreview={previewTheme}
          onDone={(t) => {
            display.update({ theme: t });
            markThemeChosen();
            setThemeFirst(false);
            setLookChosen(true);
          }}
        />
      );
    }
    return (
      <SetupView
        onLook={lookChosen ? () => setThemeFirst(true) : undefined}
        onDone={handleSetupDone}
        resume={resumeSetup}
        adding={addingAccount}
        fromLocal={loginFromLocal}
        onBackToLocal={() => setLoginFromLocal(null)}
        onRestoreAccount={handleRestoreAccount}
        onLoggedIn={handleLoggedIn}
        onLocalDone={handleLocalDone}
      />
    );
  }

  // Issue の詳細。重ねて出す（ほかの画面・スマホ）か、タスクの右の欄に出す（inline）
  function renderIssueDetail(n: number | null, inline: boolean, onClose: () => void, onOpen: (n: number, fallback?: GitHubIssue) => void) {
    // 送っている途中の仮の Issue（まだ GitHub に番号がない）は、詳細を出さない
    if (n === null || isSending(n)) return null;
    const issueObj = gh.issues.find((i) => i.number === n)
      || gh.closedIssues.find((i) => i.number === n)
      || (openedFallback?.number === n ? openedFallback : undefined);
    if (!issueObj) return null;
    return (
      <IssueDetailModal
        // 親・子へ移ったら、書きかけの状態を持ち越さないよう作り直す
        key={issueObj.number}
        inline={inline}
        issue={issueObj}
        onClose={onClose}
        listComments={gh.listComments}
        createComment={gh.createComment}
        updateComment={gh.updateComment}
        availableLabels={gh.visibleLabels}
        milestones={gh.milestones}
        collaborators={gh.collaborators}
        updateIssue={updateIssue}
        onCloseIssue={closeIssue}
        onReopenIssue={reopenIssue}
        onToggleTodo={gh.updateIssueBody}
        reminders={gh.reminders}
        onAddReminder={gh.addReminder}
        onRemoveReminder={gh.removeReminder}
        allIssues={[...gh.issues, ...gh.closedIssues]}
        onOpenIssue={onOpen}
        subIssueApi={subIssueApi}
        listTimeline={gh.listTimelineAt}
        onShowCommit={showTimelineCommit}
        onSetEstimate={gh.setEstimate}
        columns={boardColumns(gh.boardConfig)}
        onStatusChange={gh.changeIssueStatus}
        onPromote={gh.promoteIssue}
        artifacts={gh.owner ? { owner: gh.owner, repo: gh.repo, folder } : undefined}
        me={gh.currentUser}
        onAskHelp={gh.isLocal ? undefined : (i) => void askHelp(i)}
        commentsVersion={commentsVersion}
        start={startWith?.number === issueObj.number ? startWith : null}
        onStarted={clearStart}
      />
    );
  }

  const bottomNav = (
    <nav className="bottom-nav">
      {dockItems.map((item) => (
        <button
          key={item.key}
          className={`bottom-nav-btn ${navActive === item.key ? "active" : ""}`}
          onClick={() => setView(item.key)}
          aria-label={item.label}
        >
          {navActive === item.key && <span className="bottom-nav-active-bg" aria-hidden="true" />}
          {item.key === "menu" && activity.todos.length > 0 && <span className="bottom-nav-badge">{activity.todos.length}</span>}
          {/* メニューから開いた画面では、メニューへ戻るボタンになる */}
          {phone && item.key === "menu" && view !== "menu" && navActive === "menu" ? (
            <span className="bottom-nav-icon bottom-nav-back">‹</span>
          ) : (
            <span className="bottom-nav-icon">{item.icon}</span>
          )}
          <span className="bottom-nav-label" aria-hidden="true">{item.phone ?? item.label}</span>
        </button>
      ))}
    </nav>
  );

  const shell = (
    <main className={`app app-shell sb-${display.settings.sidebarPosition}${sidebarCollapsed ? " sb-hidden" : ""} motion-${display.settings.motion}`}
      data-view={view}>
      {/* たたんだサイドバーは、画面の端にマウスを寄せると出てくる */}
      {sidebarCollapsed && (
        <div className="sidebar-hotzone" aria-hidden="true" onMouseEnter={showSidebar} onMouseLeave={hideSidebarSoon} />
      )}
      {/* サイドバー（PC。置く場所は 設定 → 表示 で左右上下から選べる） */}
      <aside
        className={`sidebar${sidebarCollapsed && sidebarPeek ? " peek" : ""}`}
        onMouseEnter={sidebarCollapsed ? showSidebar : undefined}
        onMouseLeave={sidebarCollapsed ? hideSidebarSoon : undefined}
        onFocus={sidebarCollapsed ? showSidebar : undefined}
        onBlur={
          sidebarCollapsed
            ? (e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) hideSidebarSoon();
              }
            : undefined
        }
      >
        {/* アプリの名前は窓の題にあるので出さない。区分の見出しは線にする（名前は読み上げのために残す。#311） */}
        <div className="sidebar-top">
          {projectSelect}
        </div>
        <nav className="sidebar-nav">
          <div className="sidebar-group">{HOME_GROUP}</div>
          {HOME_ITEMS.map(renderNavItem)}
          <div className="sidebar-group">{tr("タスク")}</div>
          {TASK_ITEMS.map(renderNavItem)}
          <div className="sidebar-group">{tr("リポジトリ")}</div>
          {REPO_ITEMS.map(renderNavItem)}
        </nav>
        <div className="sidebar-bottom">
          {renderNavItem(SETTINGS_ITEM)}
          <button
            className="sidebar-item sidebar-toggle"
            onClick={toggleSidebar}
            title={sidebarCollapsed ? tr("サイドバーを固定する（Ctrl+B）") : tr("サイドバーをたたむ（Ctrl+B）")}
            aria-label={sidebarCollapsed ? tr("サイドバーを固定する（Ctrl+B）") : tr("サイドバーをたたむ（Ctrl+B）")}
          >
            <span className="sidebar-icon">{sidebarCollapsed ? "📌" : HIDE_ARROW[display.settings.sidebarPosition]}</span>
          </button>
        </div>
        {/* 一番下: ログインしているアカウント（押すとメニュー）。ローカルのプロジェクトでは使う人の名前だけ */}
        {gh.isLocal ? (
          <LocalPerson name={gh.currentUser} />
        ) : (
          <AccountMenu
            login={gh.currentUser}
            onOpenTokens={openTokens}
            onSignOut={handleSignOut}
            onOpenAccounts={() => setAccountPicker("menu")}
          />
        )}
      </aside>

      <div className="app-main">
        {/* 上のバー（PC） */}
        <header className="topbar">
          <h1 className="topbar-title">{currentLabel}</h1>
          {repoView && git.status && (
            <GitToolbar git={git} actions={gitActions} onOpenCommit={handleOpenCommit} remote={!gh.isLocal} />
          )}
          <div className="topbar-right">
            {/* 文鳥のテーマ: パートナーの文鳥は、ボード以外の画面では上のバーにとまる（ボードでは止まり木にいる） */}
            {display.settings.theme === "buncho" && view !== "kanban" && (
              <span className="topbar-partner" aria-hidden="true">
                <Buncho />
              </span>
            )}
            {/* git の操作の結果は右下に出すので、リポジトリの画面では場所をツールバーにゆずる。いつもの「接続済み」は出さない（#311） */}
            {!(repoView && git.status) && jaOf(gh.status) !== "接続済み" && <span className="status-text">{gh.status}</span>}
            {view === "work" && workIssue && !gh.isLocal && (
              <button type="button" className="btn-help" onClick={() => void askHelp(workIssue)} title={tr("チームの人を @ で呼んで、{title} にコメントを残します", { title: workIssue.title })}>
                {trx("🆘<0> 助けを求める</0>", undefined, [<span className="btn-help-lb" />])}
              </button>
            )}
            {sendingCount > 0 && (
              <span className="sending-top" role="status" title={tr("GitHub に送っています（返事が来るまで）")}>
                <i className="sending-spin" aria-hidden="true" />
                <SendingBird />
                {trx("送っています {sendingCount}", { sendingCount })}
              </span>
            )}
            {!gh.isLocal && syncIndicator}
            {display.settings.memoButton === "bar" && <MemoBarButton />}
            {!isMobile && (
              <button
                type="button"
                className={`nt-bell${noticesOpen ? " on" : ""}`}
                onClick={() => setNoticesOpen((v) => !v)}
                aria-label={tr("通知")}
                aria-expanded={noticesOpen}
                title={notices.dot ? tr("通知（新しい通知があります）") : tr("通知（届いた通知のりれき）")}
              >
                🔔{notices.dot && <i className="nt-bell-dot" aria-hidden="true" />}
              </button>
            )}
            {!isMobile && (
              <button
                type="button"
                className="topbar-help"
                onClick={() => void openManual(manualSection(view))}
                aria-label={tr("この画面の説明（マニュアル）")}
                title={tr("この画面（{currentLabel}）の説明を、マニュアルで開きます（F1）", { currentLabel })}
              >
                ？
              </button>
            )}
            <button className="btn-sm topbar-kbd" onClick={() => { setShowPalette(true); }}
              title={tr("コマンドパレット（Ctrl+K）")} aria-label={tr("コマンドパレット（Ctrl+K）")}>
              🔍
            </button>
          </div>
        </header>

        {/* ヘッダー（スマホ） */}
        {phone ? (
          <PhoneHead title={view === "pulls" && pullSelected !== null ? `#${pullSelected}` : currentLabel || MENU_ITEM.label} owner={gh.owner} name={projectLabel} />
        ) : (
          <header className="header mobile-header">
            <h1 className="header-title" style={{ margin: 0, fontSize: "var(--font-xl)" }}>Life Manager</h1>
            {projectSelect}
            {!gh.isLocal && syncIndicator}
          </header>
        )}

        {/* アップデート通知バナー */}
        {updateAvailable && !updateBannerHidden && (
          <div className="update-banner">
            <span>{trx("新しいバージョン {version} が利用可能です", { version: updateAvailable.version })}</span>
            <button className="btn-primary" onClick={performUpdate} disabled={updating} style={{ fontSize: "var(--font-sm)", padding: "4px 12px" }}>
              {updating ? tr("更新中...") : tr("今すぐ更新")}
            </button>
            <button className="btn-sm" onClick={() => setUpdateBannerHidden(true)} style={{ padding: "4px 8px" }}>
              {tr("後で")}
            </button>
          </div>
        )}

        {/* トークンの期限が近い・切れた・使えないときの通知 */}
        <TokenBanner owner={gh.owner} repo={gh.repo} onOpenSettings={openTokens} />

        {/* 画面（切り替えるたびにイージング付きで表示。作業・ブランチ・全体図のあいだは寄る・引く動き） */}
        <div key={view} className={`view-enter${viewAnim.current.anim}`}>
          {/* 作業（取り組み中の Issue と git の作業） */}
          {view === "work" && (
            <WorkView
              onOpenMilestones={() => setView("milestones")}
              onAddOnBoard={(n) => {
                if (n !== null) setBoardFocus({ milestone: n, nonce: Date.now() });
                setView("kanban");
              }}
              owner={gh.owner}
              repo={gh.repo}
              folder={folder}
              onSetFolder={(path) => localFolders.setFolder(gh.owner, gh.repo, path)}
              git={git}
              actions={gitActions}
              issues={workIssues}
              onOpenIssue={setSelectedIssue}
              currentUser={gh.currentUser}
              onStartIssue={startWork}
              onCloseIssue={closeIssue}
              onReopenIssue={reopenIssue}
              closedIssues={gh.closedIssues}
              onCreatePull={createPull}
              onOpenPull={openPull}
              draft={commitDraft}
              onDraftChange={setCommitDraft}
              commitRequest={commitRequest}
              onCommitRequestHandled={clearCommitRequest}
              onOpenSetup={openSetup}
              setupVersion={setupVersion}
              onFileMenu={openFileMenu}
              milestones={gh.milestones}
              onListComments={gh.listComments}
              onComment={gh.createComment}
              members={gh.collaborators}
              onStopIssue={(n) => changeIssueStatus(n, "状態:未着手")}
              onHandOverIssue={gh.isLocal ? undefined : (n, to) => updateIssue(n, { assignees: [to] })}
            />
          )}

          {/* ブランチ・全体図 */}
          {historyView && (
            <div className={phone && view === "branches" ? undefined : "repo-screen"}>
              {hist.history?.source === "github" && !isMobile && (
                <div className="repo-source">
                  {tr("GitHub にある状態を表示しています。")}
                  <button type="button" className="btn-sm" onClick={() => setView("work")}>
                    {tr("作業フォルダを決める")}
                  </button>
                </div>
              )}
              {!hist.history && phone ? (
                <PhoneHistoryWait error={hist.error} loading={hist.loading} onReload={hist.reload} />
              ) : !hist.history ? (
                <div className="content">
                  {hist.error && folder && gh.isLocal && gitApi.isNotRepoError(hist.error) ? (
                    // 作品のフォルダがまだ git でない（git init を「あとで」にした）: git init を出す。したら、状態が変わって履歴を読み直す（7-3 #415）
                    <NotGitFolder folder={folder} git={git} />
                  ) : hist.error ? (
                    <div className="work-setup">
                      <h2>{tr("履歴を読めませんでした")}</h2>
                      <p className="local-folder-message local-folder-message--error">{hist.error}</p>
                      <button type="button" className="btn-sm" onClick={hist.reload}>
                        {tr("もう一度読み込む")}
                      </button>
                    </div>
                  ) : (
                    <p className="work-loading">{tr("履歴を読み込んでいます…")}</p>
                  )}
                </div>
              ) : view === "branches" && phone ? (
                <PhoneBranches
                  history={hist.history}
                  entries={branchEntries}
                  byHash={byHash}
                  selected={selectedBranch}
                  onSelect={setRepoBranch}
                  focusCommit={focusCommit}
                  onFocusHandled={clearFocusCommit}
                  repoUrl={gh.isLocal ? null : `https://github.com/${gh.owner}/${gh.repo}`}
                  loading={hist.loading}
                  onReload={hist.reload}
                  onOpenCommit={setTimelineCommit}
                  onOpenOverview={() => setView("overview")}
                />
              ) : view === "branches" ? (
                <BranchesView
                  history={hist.history}
                  entries={branchEntries}
                  byHash={byHash}
                  selected={selectedBranch}
                  onSelect={setRepoBranch}
                  focusCommit={focusCommit}
                  onFocusHandled={clearFocusCommit}
                  status={hist.history.source === "local" ? git.status : null}
                  actions={hist.history.source === "local" ? gitActions : null}
                  onOpenWork={() => setView("work")}
                  onOpenOverview={() => setView("overview")}
                  onCommitMenu={openCommitMenu}
                  onBranchMenu={openBranchMenu}
                  remote={!gh.isLocal}
                />
              ) : (
                <OverviewView
                  history={hist.history}
                  entries={branchEntries}
                  byHash={byHash}
                  selected={selectedBranch}
                  onSelect={setRepoBranch}
                  onOpenCommit={openCommit}
                  changes={hist.history.source === "local" ? git.status?.files.length ?? 0 : 0}
                  onOpenWork={() => setView("work")}
                  branchStyle={display.settings.branchStyle}
                  onBranchStyleChange={(branchStyle) => display.update({ branchStyle })}
                  home={homeOf}
                  onCommitMenu={openCommitMenu}
                  onBranchMenu={openBranchMenu}
                  loading={hist.loading}
                  onReload={hist.reload}
                  onShowCommit={setTimelineCommit}
                  onOpenBranch={() => setView("branches")}
                />
              )}
            </div>
          )}

          {/* プルリク */}
          {/* GitHub にしかない画面は、ローカルのプロジェクトに切り替えた直後（オーバービューへ移る前）にも描かない（4-7 #161） */}
          {view === "pulls" && gh.connected && !gh.isLocal && (
            <PullsView
              owner={gh.owner}
              repo={gh.repo}
              currentUser={gh.currentUser}
              collaborators={gh.collaborators}
              issues={workIssues}
              closedIssues={gh.closedIssues}
              onOpenIssue={openIssue}
              selected={pullSelected}
              onSelect={setPullSelected}
              createRequest={pullCreate}
              onCreateRequestHandled={clearPullCreate}
              onMerged={(closes) => {
                void gh.loadAll();
                void gh.clearStatusAfterMerge(closes);
              }}
              onPullCreatedForIssue={(n) => changeIssueStatus(n, "状態:チェック待ち")}
              onFixLocally={folder && git.status ? fixPullLocally : undefined}
              localBranch={git.status?.branch ?? null}
              onOpenRun={openRun}
              start={startWith}
              onStarted={clearStart}
            />
          )}

          {/* Actions */}
          {view === "actions" && gh.connected && !gh.isLocal && (
            <ActionsView
              owner={gh.owner}
              repo={gh.repo}
              actions={actions}
              onOpenPull={openPull}
              focus={actionsFocus}
              onFocusHandled={clearActionsFocus}
              currentUser={gh.currentUser}
              folder={folder ?? null}
              onPlacedWorkflow={(file) => {
                git.notify("ok", tr("{file} を作業フォルダに置きました。チェックを入れてコミットし、プッシュすると Actions が動き始めます", { file }));
                git.refresh();
                setView("work");
              }}
            />
          )}

          {/* リリース */}
          {view === "releases" && gh.connected && !gh.isLocal && (
            <ReleasesView
              owner={gh.owner}
              repo={gh.repo}
              currentUser={gh.currentUser}
              issueTitle={(n) => issueIndex.find(n)?.title ?? null}
              onOpenIssue={openIssue}
              onMilestonesChanged={gh.loadAll}
            />
          )}

          {/* ヒストリー（あなたがすること・チームの動き） */}
          {view === "activity" && gh.connected && !gh.isLocal && (
            <ActivityView owner={gh.owner} repo={gh.repo} activity={activity} onOpenIssue={openIssue} onOpenPull={openPull} onOpenRun={(runId) => openRun(runId)}
              team={gh.collaborators} motion={display.settings.motion === "normal"} milestones={gh.milestones} issues={gh.issues} closedIssues={gh.closedIssues}
              today={{
                closedIssues: gh.closedIssues,
                events: activity.feed?.events ?? null,
                me: gh.currentUser,
                folder,
                gitOps: git.opCount,
                onOpenIssue: openIssue,
                onOpenJournal: () => setView("timeline"),
              }} />
          )}

          {/* オーバービュー（タスクの数・チームのペース） */}
          {view === "menu" && gh.connected && phone && (
            <PhoneMenu
              team={gh.isLocal ? null : <TeamWork key={`${gh.owner}/${gh.repo}`} owner={gh.owner} repo={gh.repo} team={gh.collaborators} motion={display.settings.motion === "normal"} compact />}
              nums={
                <>
                  <PhoneNums issues={gh.issues} />
                  <PhoneStates issues={gh.issues} stateOrder={stateOrder} />
                </>
              }
              todos={gh.isLocal ? null : <PhoneTodos todos={activity.todos} ready={!!activity.feed} onOpen={openTodo} />}
              todoCount={activity.todos.length}
              tiles={([
                { key: "activity", icon: "📰", label: tr("ヒストリー"), badge: activity.todos.length || undefined, onOpen: () => setView("activity") },
                { key: "gantt", icon: "📐", label: tr("ガント"), onOpen: () => setView("gantt") },
                { key: "branches", icon: BRANCHES_ITEM.icon, label: BRANCHES_ITEM.label, onOpen: () => setView("branches") },
                { key: "routines", icon: "🔄", label: tr("ルーチン"), onOpen: () => setView("routines") },
                { key: "memo", icon: "📝", label: tr("メモ"), onOpen: openMemo },
                { key: "repo", icon: "📦", label: tr("リポジトリ"), onOpen: () => setRepoSheet(true) },
                { key: "insights", icon: "📈", label: tr("オーバー\nビュー"), onOpen: () => setView("insights") },
                { key: "settings", icon: SETTINGS_ITEM.icon, label: SETTINGS_ITEM.label, onOpen: () => setView("settings") },
              ] satisfies PhoneTile[]).filter((t) => !hidden.includes(t.key as ViewType))}
            />
          )}
          {view === "menu" && gh.connected && !phone && (
            <MobileMenu
              onOpen={setView}
              team={gh.isLocal ? null : <TeamWork key={`${gh.owner}/${gh.repo}`} owner={gh.owner} repo={gh.repo} team={gh.collaborators} motion={display.settings.motion === "normal"} compact onOpen={() => setView("activity")} />}
              todo={gh.isLocal ? null : <MenuTodos todos={activity.todos} ready={!!activity.feed} onOpen={() => setView("activity")} />}
              tiles={([
                ...MENU_TASK_KEYS.map((key): MenuTile => {
                  const item = TASK_ITEMS.find((i) => i.key === key)!;
                  const note = key === "milestones" ? nearestMilestone?.title : undefined;
                  return { key, icon: item.icon, label: item.label, note };
                }),
                { key: "branches", icon: BRANCHES_ITEM.icon, label: BRANCHES_ITEM.label },
                { key: "activity", icon: "📰", label: tr("ヒストリー"), badge: activity.todos.length || undefined },
                { key: "settings", icon: SETTINGS_ITEM.icon, label: SETTINGS_ITEM.label },
              ] satisfies MenuTile[]).filter((t) => !hidden.includes(t.key))}
              overview={
                <InsightsView
                  compact
                  onMore={() => setView("insights")}
                  issues={gh.issues}
                  closedIssues={gh.closedIssues}
                  milestones={gh.milestones}
                  labels={gh.visibleLabels}
                  collaborators={gh.collaborators}
                  owner={gh.owner}
                  repo={gh.repo}
                  stateOrder={stateOrder}
                  onSelectIssue={setSelectedIssue}
                  onListTimeline={gh.listTimeline}
                />
              }
            />
          )}

          {view === "insights" && gh.connected && (
            <InsightsView
              events={activity.feed?.events ?? null}
              onAddNickname={gh.nicknamesRead && !nicknameOf(gh.currentUser) ? () => openSettings("connection", "settings-nickname") : undefined}
              me={gh.currentUser}
              today={gh.isLocal ? {
                closedIssues: gh.closedIssues,
                events: null,
                me: gh.currentUser,
                folder,
                gitOps: git.opCount,
                onOpenIssue: openIssue,
                onOpenJournal: () => setView("timeline"),
              } : undefined}
              onSelectMember={(login) => {
                setAssigneeRequest({ login, at: Date.now() });
                setView("dashboard");
              }}
              issues={gh.issues}
              closedIssues={gh.closedIssues}
              milestones={gh.milestones}
              labels={gh.visibleLabels}
              collaborators={gh.collaborators}
              owner={gh.owner}
              repo={gh.repo}
              stateOrder={stateOrder}
              onSelectIssue={setSelectedIssue}
              onListTimeline={gh.listTimeline}
            />
          )}

          {/* ダッシュボード */}
          {view === "dashboard" && gh.connected && (
            <DashboardView
              key={`${gh.owner}/${gh.repo}`}
              project={`${gh.owner}/${gh.repo}`}
              assigneeRequest={assigneeRequest}
              onAssigneeRequestHandled={() => setAssigneeRequest(null)}
              issues={gh.issues}
              closedIssues={gh.closedIssues}
              labels={gh.visibleLabels}
              milestones={gh.milestones}
              collaborators={gh.collaborators}
              currentUser={gh.currentUser}
              filters={filters}
              onFiltersChange={setFilters}
              onClose={gh.closeIssue}
              onReopen={gh.reopenIssue}
              onPromote={gh.promoteIssue}
              onStatusChange={gh.changeIssueStatus}
              onUpdateIssue={gh.updateIssue}
              onListTemplates={gh.listIssueTemplates}
              onAddTemplates={gh.addIssueTemplates}
              onCreateIssue={gh.createIssue}
              onRefresh={gh.loadAll}
              onSelectIssue={taskSplit ? selectTask : openIssueFromList}
              onAddReminder={gh.addReminder}
              savedViews={gh.savedViews}
              onSaveViews={gh.saveSavedViews}
              stateOrder={stateOrder}
              columns={boardColumns(gh.boardConfig)}
              onOpenNumber={(n) => void openNumber(n)}
              draft={taskDraft}
              onDraftHandled={() => setTaskDraft(null)}
              onEnsureEstimateLabel={gh.ensureEstimateLabel}
              status={gh.status}
              splitCapable={!isMobile && wideEnough}
              onSplitChange={setTaskSplit}
              selectedIssue={taskSelected}
              detail={taskSplit ? renderIssueDetail(taskSelected, true, () => selectTask(null), openTask) : null}
            />
          )}

          {/* ボード */}
          {view === "kanban" && gh.connected && (
            <KanbanView
              owner={gh.owner}
              repo={gh.repo}
              workingIssue={loadWorkIssue(gh.owner, gh.repo, gh.currentUser)}
              onOpenPull={openPull}
              issues={gh.issues}
              labels={gh.visibleLabels}
              milestones={gh.milestones}
              collaborators={gh.collaborators}
              boardConfig={gh.boardConfig}
              currentUser={gh.currentUser}
              onStatusChange={gh.changeIssueStatus}
              onCloseIssue={closeIssue}
              onReopenIssue={reopenIssue}
              onPromote={gh.promoteIssue}
              onSelectIssue={setSelectedIssue}
              look={display.settings.theme}
              onAssignToMe={gh.assignToMe}
              onOpenBoardSettings={() => openSettings("tasks", "settings-board")}
              onCreateIssue={gh.createIssue}
              focus={boardFocus}
            />
          )}

          {/* マイルストーン */}
          {view === "milestones" && gh.connected && (
            <MilestoneView
              local={gh.isLocal}
              milestones={gh.milestones}
              closedMilestones={gh.closedMilestones}
              issues={gh.issues}
              closedIssues={gh.closedIssues}
              onCreateMilestone={gh.createMilestone}
              onCreateIssue={gh.createIssue}
              onUpdateMilestone={gh.updateMilestone}
              onCloseMilestone={gh.closeMilestone}
              onReopenMilestone={gh.reopenMilestone}
              onRefresh={gh.loadMilestones}
              onSelectIssue={setSelectedIssue}
              columns={boardColumns(gh.boardConfig)}
              onCloseIssue={closeIssue}
              onReopenIssue={reopenIssue}
              onPromote={gh.promoteIssue}
              onStatusChange={gh.changeIssueStatus}
              repoKey={`${gh.owner}/${gh.repo}`}
              quest={display.settings.theme === "quest"}
              bar={display.settings.milestoneBar}
              onAddOnBoard={(n) => {
                setBoardFocus({ milestone: n, nonce: Date.now() });
                setView("kanban");
              }}
            />
          )}

          {/* ルーチン */}
          {view === "routines" && gh.connected && (
            <RoutinesView
              routines={gh.routines}
              availableLabels={gh.visibleLabels}
              onSave={gh.saveRoutines}
              onRefresh={gh.loadRoutines}
            />
          )}

          {/* タイムライン */}
          {view === "timeline" && gh.connected && (
            <TimelineView
              key={`${gh.owner}/${gh.repo}`}
              issues={gh.issues}
              closedIssues={gh.closedIssues}
              milestones={gh.milestones}
              me={gh.currentUser}
              onListJournalDays={gh.listJournalDays}
              onGetNotes={gh.getJournalNotes}
              members={gh.isLocal ? [] : gh.collaborators}
              local={gh.isLocal}
              readOnly={gh.isLocal && !!gh.projects.find((p) => p.owner === gh.owner && p.repo === gh.repo)?.migrated}
              onSaveNotes={gh.saveJournalNotes}
              onSelectIssue={setSelectedIssue}
              share={gh.isLocal ? { onDiscord: gh.sendDailyReport, onSaveMarkdown: gh.exportJournalMarkdown, onStatus: gh.setStatus } : undefined}
            />
          )}

          {/* ガントチャート */}
          {view === "gantt" && gh.connected && (
            <GanttView
              issues={gh.issues}
              closedIssues={gh.closedIssues}
              milestones={gh.milestones}
              labels={gh.visibleLabels}
              collaborators={gh.collaborators}
              currentUser={gh.currentUser}
              onSelectIssue={setSelectedIssue}
              onUpdateIssueBody={gh.updateIssueBody}
              barColors={display.settings.ganttColors}
              onOpenColorSettings={() => openSettings("display", "settings-gantt-colors")}
            />
          )}

          {/* 設定 */}
          {view === "settings" && (
            <SettingsView
              key={settingsNonce}
              onOpenAccounts={() => setAccountPicker("menu")}
              labels={gh.visibleLabels}
              owner={gh.owner}
              repo={gh.repo}
              onSetupLabels={gh.setupLabels}
              onSaveNickname={gh.saveNickname}
              discordIds={gh.discordIds}
              onSaveDiscordId={gh.saveDiscordId}
              members={gh.collaborators}
              onUpdateLabel={gh.updateLabel}
              onDeleteLabel={gh.deleteLabel}
              onCreateLabel={gh.createLabel}
              notificationSchedules={gh.notificationSchedules}
              onSaveNotificationSchedules={gh.saveNotificationSchedules}
              onStatus={setStatus}
              projects={gh.projects}
              onOpenAddRepo={() => setAddRepoOpen(true)}
              onTokensChanged={gh.loadAll}
              onSignOut={handleSignOut}
              displaySettings={display.settings}
              onChangeDisplaySettings={display.update}
              estimateUnit={gh.estimateUnit}
              onSaveEstimateUnit={gh.saveEstimateUnit}
              onOpenSetup={openSetup}
              setupVersion={setupVersion}
              localFolder={folder}
              onOpenWork={() => setView("work")}
              eventNotifConfig={gh.eventNotifConfig}
              eventNotifRead={gh.eventNotifRead}
              onSaveEventNotifConfig={gh.saveEventNotifConfig}
              login={gh.currentUser}
              boardConfig={gh.boardConfig}
              onSaveBoardConfig={gh.saveBoardConfig}
              update={{ available: updateAvailable, updating }}
              onCheckUpdate={checkForUpdate}
              onRunUpdate={performUpdate}
              initialPane={settingsPane ?? undefined}
              initialSection={settingsSection ?? undefined}
              onTestNotice={notices.test}
              onOpenMigrated={async (o, r, root) => {
                // GitHub へ移した: 作業フォルダは同じ作品のフォルダ。一覧を読み直して、GitHub のプロジェクトに切り替える（4-9 #163）
                await localFolders.setFolder(o, r, root);
                await gh.loadProjects();
                await handleSwitchProject(o, r);
                setView("dashboard");
              }}
              onMigrated={() => void gh.loadProjects()}
            />
          )}
        </div>
      </div>

      {/* git の操作の結果、操作のメニュー、操作の前の確認・入力、コミットの内容 */}
      <GitNotices notices={git.notices} onDismiss={git.dismissNotice} />
      {/* 通知: 🔔 のりれきと、アプリの中に出す知らせ（通知の窓を出さない設定のとき） */}
      {noticesOpen && <NoticesDrawer notices={notices.history} local={gh.isLocal} onOpen={openNotice} onClose={closeNotices} />}
      {notices.toasts.length > 0 && (
        <div className="nt-inapp">
          <NoticeToasts
            notices={notices.toasts.slice(0, 3)}
            more={Math.max(0, notices.toasts.length - 3)}
            onOpen={(n, act) => {
              notices.closeToast(n.id);
              openNotice(n, act);
            }}
            onClose={notices.closeToast}
            onLater={notices.later}
            onOpenHistory={() => setNoticesOpen(true)}
          />
        </div>
      )}

      {/* お祝い（完了のキラキラ・スタンプ・完了の知らせ、新しく入ったもののキラキラ） */}
      <Celebration motion={display.settings.motion === "normal"} />
      <MilestoneCelebration motion={display.settings.motion === "normal"} onCloseMilestone={gh.closeMilestone} sound={display.settings.celebrationSound} />
      {conflictNotice && folder && git.status?.conflicted && (
        <ConflictNotice
          folder={folder}
          status={git.status}
          onFix={() => { setConflictNotice(false); setView("work"); setCommitRequest({}); }}
          onAbort={() => { setConflictNotice(false); gitActions.abortOperation(); }}
          onClose={() => setConflictNotice(false)}
        />
      )}
      {/* メモの投入（📝・Ctrl+M。置く角は 設定 → 表示 で選ぶ） */}
      {gh.connected && (
        <MemoFab position={display.settings.memoButton} labels={gh.visibleLabels} repoName={projectName(gh.owner, gh.repo)} onCreateMemo={gh.createMemo} />
      )}
      {menu && <ContextMenu spec={menu} onClose={closeMenu} />}
      {addRepoOpen && (
        <AddRepoWizard
          login={isLocalProject(gh.owner) ? "" : gh.currentUser}
          projects={gh.projects}
          onAddProject={gh.addProject}
          onSetLocalFolder={localFolders.setFolder}
          // 足して切り替えたら、リポジトリを選ぶ画面も閉じる（開いたままだと、前のプロジェクトを選んだまま残る。7-4 #416）。
          // やめたときは閉じない（選ぶ画面に戻る）
          onSwitch={async (owner, repo) => {
            await handleSwitchProject(owner, repo);
            setRepoPickerOpen(false);
          }}
          onAddLocal={async (project) => {
            await handleLocalDone(project);
            setRepoPickerOpen(false);
          }}
          onNotify={gh.setStatus}
          onClose={() => setAddRepoOpen(false)}
        />
      )}
      {repoPickerOpen && (
        <RepoPicker
          projects={gh.projects}
          owner={gh.owner}
          repo={gh.repo}
          login={gh.currentUser}
          folders={localFolders.folders}
          onSwitch={handleSwitchProject}
          onRemove={gh.removeProject}
          onSetFolder={localFolders.setFolder}
          onAdd={() => setAddRepoOpen(true)}
          onOpenAccounts={() => {
            setRepoPickerOpen(false);
            setAccountPicker("menu");
          }}
          onClose={() => setRepoPickerOpen(false)}
        />
      )}
      {accountPicker && (
        <AccountPicker
          login={gh.isLocal ? "" : gh.currentUser}
          currentProjects={gh.projects.length}
          startup={accountPicker === "startup"}
          onSwitch={handleSwitchAccount}
          onAdd={handleAddAccount}
          onForget={handleForgetAccount}
          onClose={() => setAccountPicker(null)}
          switchBlocked={accountSwitchBlocked}
        />
      )}
      {gitDialog && <GitDialog key={gitDialog.title} spec={gitDialog} onClose={closeGitDialog} />}
      {gitignoreOpen && folder && <GitignoreEditor folder={folder} onSave={gitActions.saveGitignore} onClose={closeGitignore} />}
      {commitDetail && (folder || gh.owner) && (
        <CommitDetail
          source={folder ? { folder, owner: gh.owner, repo: gh.repo } : { owner: gh.owner, repo: gh.repo }}
          commit={commitDetail}
          onClose={closeCommitDetail}
        />
      )}
      {timelineCommit && gh.owner && (
        <CommitDetail source={{ owner: gh.owner, repo: gh.repo }} commit={timelineCommit} onClose={() => setTimelineCommit(null)} />
      )}
      {showConflicts && offline.status.conflicts.length > 0 && (
        <ConflictDialog
          conflicts={offline.status.conflicts}
          milestones={gh.milestones}
          onResolve={offline.resolve}
          onClose={closeConflicts}
        />
      )}
      {setup && (
        <SetupDialog
          status={setup.status}
          auto={setup.auto}
          onClose={closeSetup}
          onChanged={handleSetupChanged}
          onNotify={git.notify}
        />
      )}

      {/* リポジトリの切り替え（スマホの画面。メニューの札から） */}
      {phone && (
        <RepoSheet open={repoSheet} onClose={() => setRepoSheet(false)} projects={gh.projects} owner={gh.owner} repo={gh.repo}
          onSwitch={handleSwitchProject} onRemove={gh.removeProject} onAdd={() => setAddRepoOpen(true)} />
      )}

      {/* タスクを作るパネル（スマホの画面の「＋」から） */}
      {isMobile && gh.connected && (
        <PhoneCreate key={`${gh.owner}/${gh.repo}`} labels={gh.visibleLabels} milestones={gh.milestones} collaborators={gh.collaborators} currentUser={gh.currentUser}
          onCreate={gh.createIssue} onMore={(d) => { setTaskDraft(d); setView("dashboard"); }} />
      )}

      {/* 操作の結果とエラー（スマホ。PC では上のバーに出る） */}
      {isMobile && <PhoneStatus status={gh.status} no={gh.statusNo} />}

      {/* 戻るボタンをメニューで押したとき（スマホ） */}
      {exitHint && <div className="back-toast" role="status">{tr("もう一度押すと終わります")}</div>}

      {/* ボトムナビゲーション（スマホ）。下の帯にない画面（メニューから開いた画面）では「メニュー」を光らせる */}
      {phone ? <PhoneFoot slotRef={setPhoneSlot} notice={!gh.isLocal && syncIndicator}>{bottomNav}</PhoneFoot> : bottomNav}

      {/* Command Palette */}
      {showPalette && (
        <CommandPalette
          issues={gh.issues}
          onCreateMemo={gh.createMemo}
          onFilterChange={(label: string) => {
            if (!label) {
              setFilters({});
            } else {
              const cat = label.split(":")[0] + ":";
              setFilters((prev) => ({ ...prev, [cat]: { values: [label], mode: "any" } }));
            }
          }}
          onOpenNumber={(n) => void openNumber(n)}
          setStatus={gh.setStatus}
          onClose={() => setShowPalette(false)}
        />
      )}

      {/* Issue詳細（重ねて出す） */}
      {renderIssueDetail(selectedIssue, false, () => closeIssueDetail(selectedIssue), openIssue)}
      {/* 🆘 助けを求める（Issue の詳細の上に出すので、詳細のあと） */}
      {helpFor && (
        <HelpDialog
          issue={helpFor}
          me={gh.currentUser}
          collaborators={gh.collaborators}
          context={helpFor.context}
          onSend={async (body, to) => {
            const sent = await gh.createComment(helpFor.number, body);
            setCommentsVersion((v) => v + 1);
            const who = to.map((l) => `@${nick(l)}`).join(" ");
            // つながらないときは送信待ち（まだ呼べていない）。つながったら送る
            gh.setStatus(sent?._pending
              ? tr("🆘 {issueRef} で {who} に助けを求めるコメントは、まだ送れていません（つながったら送ります）", { issueRef: issueRef(helpFor.number), who })
              : tr("🆘 {issueRef} で {who} に助けを求めました", { issueRef: issueRef(helpFor.number), who }));
          }}
          onClose={() => setHelpFor(null)}
        />
      )}
    </main>
  );
  return (
    <IssueIndexContext.Provider value={issueIndex}>
      <SendingContext.Provider value={sendingActions}>
        <EstimateUnitContext.Provider value={gh.estimateUnit}>
          <PhoneSlotContext.Provider value={phoneSlot}>
            <PhoneMemoContext.Provider value={display.settings.memoButton}>
              <MentionContext.Provider value={mentionPeople}>{shell}</MentionContext.Provider>
            </PhoneMemoContext.Provider>
          </PhoneSlotContext.Provider>
        </EstimateUnitContext.Provider>
      </SendingContext.Provider>
    </IssueIndexContext.Provider>
  );
}

export default App;
