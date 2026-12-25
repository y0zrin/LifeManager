// リポジトリに置く設定（ルーチン・通知・リマインダー・ボード・保存した見方・見積もりの単位・イベント通知）と、Discord への知らせ
import { useState, useCallback, useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "../../lib/invoke";
import { normalizeViews, type SavedView } from "../../lib/savedViews";
import { DEFAULT_UNIT, isEstimateUnit, type EstimateUnit } from "../../lib/estimate";
import { issueRef } from "../../lib/issueRef";
import { keepSame } from "../../lib/keepSame";
import { cachedNicknames, cacheNicknames, rememberNickname, setNicknames, type Nicknames } from "../../lib/nickname";
import type { BoardConfig, EventNotificationConfig, NotificationSchedule, Reminder, Routine } from "../../lib/types";
import { setEventNotifier, type MakeEventNotice } from "../../lib/eventNotice";
import { idsToCall, type DiscordIds } from "../../lib/discordIds";
import { callsPeople, levelOf, type EventConfigRead } from "../../lib/noticeLevels";
import { pendingNote, type RepoScope } from "./shared";
import { tr, translateMessage } from "../../lib/i18n";
import { buildNotice, type NoticeWho } from "../../lib/noticeText";

const NO_IDS: DiscordIds = {};

/** me は、Discord の通知に出す、操作した人 */
export function useRepoSettings({ owner, repo, setStatus }: RepoScope, me: NoticeWho) {
  const [routines, setRoutines] = useState<Routine[]>([]);
  const [notificationSchedules, setNotificationSchedules] = useState<NotificationSchedule[]>([]);
  const [reminders, setReminders] = useState<Reminder[]>([]);
  const [boardConfig, setBoardConfig] = useState<BoardConfig | null>(null);
  // タスク一覧の「保存した見方」（config/views.yaml。チームで共有する）
  const [savedViews, setSavedViews] = useState<SavedView[]>([]);
  // 読んだままの内容（画面では形をそろえて使うので、保存のときに比べる元は別に持つ）
  const viewsRead = useRef("[]");
  // 見積もりの単位（config/estimate.yaml。チームで一つ）
  const [estimateUnit, setEstimateUnit] = useState<EstimateUnit>(DEFAULT_UNIT);
  // イベント通知の設定と、それを読んだリポジトリ（切り替えた直後に、前のリポジトリの設定で送らないように）。config が null なら、まだ保存していない
  const [eventNotif, setEventNotif] = useState<{ scope: string; config: EventNotificationConfig | null; error?: string }>({ scope: "", config: null });
  // Discord で @ で呼ぶための ID（#589）と、それを読んだリポジトリ
  const [discordIdState, setDiscordIdState] = useState<{ scope: string; ids: DiscordIds }>({ scope: "", ids: {} });
  const discordIds = discordIdState.scope === `${owner}/${repo}` ? discordIdState.ids : NO_IDS;
  // メンバーのニックネーム（config/members.yaml）。画面は lib/nickname の nick() で出すので、ここの値は描き直すために持つ。
  // read は、このリポジトリの分を読み終えたか（読むまでは、前に読んだものを出す）
  const [nicknames, setNicknameState] = useState<{ names: Nicknames; read: boolean }>({ names: {}, read: false });
  const scope = `${owner}/${repo}`;
  const scopeNow = useRef(scope);
  scopeNow.current = scope;
  const eventNotifHere = eventNotif.scope === scope ? eventNotif : null;
  const eventNotifConfig = eventNotifHere?.config ?? null;
  // 読む前と読めなかった時は、設定を変えられない（保存すると、チームの設定を既定で上書きする）
  const eventNotifRead: EventConfigRead = !eventNotifHere ? "loading" : eventNotifHere.error !== undefined ? { error: eventNotifHere.error } : "ok";
  // 保存した時刻。書いた直後は、GitHub から古い内容が返ることがある
  const savedAt = useRef(0);

  /** 設定を保存したばかりか（そのあいだは、画面を移っても読み直さない） */
  const justSaved = useCallback(() => Date.now() - savedAt.current < 10_000, []);

  async function saveConfig(cmd: string, args: Record<string, unknown>): Promise<string> {
    savedAt.current = Date.now();
    const result = await invoke<string>(cmd, { owner, repo, ...args });
    savedAt.current = Date.now();
    return result;
  }

  // --- ロード ---

  const loadRoutines = useCallback(async () => {
    try {
      const result = await invoke("get_routines", { owner, repo });
      setRoutines(keepSame(JSON.parse(result as string)));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const loadNotificationSchedules = useCallback(async () => {
    try {
      const result = await invoke("get_notification_schedules", { owner, repo });
      setNotificationSchedules(keepSame(JSON.parse(result as string)));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const loadReminders = useCallback(async () => {
    try {
      const result = await invoke("get_reminders", { owner, repo });
      setReminders(keepSame(JSON.parse(result as string)));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const loadBoardConfig = useCallback(async () => {
    try {
      const result = await invoke("get_board_config", { owner, repo });
      const parsed = JSON.parse(result as string);
      if (parsed) {
        setBoardConfig(keepSame(parsed));
      }
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const loadEventNotifConfig = useCallback(async () => {
    try {
      const result = await invoke("get_event_notification_config", { owner, repo });
      const config = JSON.parse(result as string) as EventNotificationConfig | null;
      if (scopeNow.current === `${owner}/${repo}`) setEventNotif(keepSame({ scope: `${owner}/${repo}`, config }));
    } catch (e) {
      console.error(e);
      // 前に読めていれば、それを使い続ける
      if (scopeNow.current === `${owner}/${repo}`) setEventNotif((cur) => (cur.scope === `${owner}/${repo}` && cur.error === undefined ? cur : { scope: `${owner}/${repo}`, config: null, error: String(e) }));
    }
  }, [owner, repo]);

  const loadSavedViews = useCallback(async () => {
    try {
      const result = await invoke("get_saved_views", { owner, repo });
      viewsRead.current = result as string;
      setSavedViews(keepSame(normalizeViews(JSON.parse(result as string))));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const loadEstimateConfig = useCallback(async () => {
    try {
      const result = await invoke("get_estimate_config", { owner, repo });
      const parsed = JSON.parse(result as string) as { unit?: unknown } | null;
      setEstimateUnit(isEstimateUnit(parsed?.unit) ? parsed.unit : DEFAULT_UNIT);
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const showNicknames = useCallback((names: Nicknames, read: boolean) => {
    setNicknames(names);
    setNicknameState(keepSame({ names, read }));
  }, []);

  useEffect(() => {
    showNicknames(owner && repo ? cachedNicknames(owner, repo) : {}, false);
  }, [owner, repo, showNicknames]);

  const loadNicknames = useCallback(async () => {
    try {
      const names = JSON.parse(await invoke<string>("get_nicknames", { owner, repo })) as Nicknames;
      // 読んでいるあいだに別のプロジェクトへ移っていたら、そちらの画面には出さない
      if (scopeNow.current !== `${owner}/${repo}`) return;
      cacheNicknames(owner, repo, names);
      showNicknames(names, true);
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo, showNicknames]);

  const loadDiscordIds = useCallback(async () => {
    try {
      const ids = JSON.parse(await invoke<string>("get_discord_ids", { owner, repo })) as DiscordIds;
      if (scopeNow.current === `${owner}/${repo}`) setDiscordIdState(keepSame({ scope: `${owner}/${repo}`, ids }));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  /** メンバーが自分で登録した物（config/members.yaml） */
  const loadMembers = useCallback(async () => {
    await Promise.all([loadNicknames(), loadDiscordIds()]);
  }, [loadNicknames, loadDiscordIds]);

  /** プロジェクトを切り替えるとき、前のリポジトリの設定を消す（イベント通知の設定は、リポジトリの名前と一緒に持つので消さなくてよい） */
  function clear() {
    setRoutines([]);
    setNotificationSchedules([]);
    setReminders([]);
    setBoardConfig(null);
    setSavedViews([]);
    viewsRead.current = "[]";
    savedAt.current = 0;
    setEstimateUnit(DEFAULT_UNIT);
  }

  // --- イベント通知ヘルパー ---

  const eventNotice: MakeEventNotice = (event, title, text, more) => {
    const level = levelOf(eventNotifConfig, event);
    // 設定を読めていない間は、全員を呼ばない
    const everyone = level === "everyone" && eventNotifRead === "ok";
    const calls = eventNotifRead === "ok" && callsPeople(eventNotifConfig) ? idsToCall(discordIds, more?.calls ?? [], me.login) : [];
    // 呼ぶ相手がいれば、送らない設定のイベント（タスクの編集など）でも送る
    if (level === "off" && calls.length === 0) return null;
    return buildNotice(more?.event ?? event, { title, text, url: more?.url, everyone, calls }, me);
  };
  setEventNotifier(owner, repo, eventNotice);

  // --- ルーチン操作 ---
  // 一覧の設定（ルーチン・リマインダー・通知・保存した見方）は、画面が読んだ一覧（base）も渡す。
  // そのあとでコマンドやほかの人が変えた分は、消さずに残る（7-40 #508）

  async function saveRoutines(routinesList: Routine[]) {
    try {
      const json = JSON.stringify(routinesList);
      const result = await saveConfig("save_routines", { routines: json, base: JSON.stringify(routines) });
      setRoutines(routinesList);
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- 通知 ---

  async function sendNotification(title: string, body: string) {
    try {
      await invoke("send_notification", { title, body });
      setStatus(tr("通知を送信しました"));
    } catch (e) {
      setStatus(tr("通知エラー: ") + e);
    }
  }

  // --- リマインダー ---

  async function addReminder(issueNumber: number, title: string, datetime: string, channels: string[]) {
    try {
      const newReminder: Reminder = { issue_number: issueNumber, title, datetime, channels };
      const updated = [...reminders, newReminder];
      const json = JSON.stringify(updated);
      const result = await saveConfig("save_reminders", { reminders: json, base: JSON.stringify(reminders) });
      await invoke("refresh_scheduler");
      setReminders(updated);
      setStatus(tr("{issueRef} のリマインダーを設定しました{pendingNote}", { issueRef: issueRef(issueNumber), pendingNote: pendingNote(result) }));
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  async function removeReminder(issueNumber: number, datetime: string) {
    try {
      const updated = reminders.filter(
        (r) => !(r.issue_number === issueNumber && r.datetime === datetime)
      );
      const json = JSON.stringify(updated);
      const result = await saveConfig("save_reminders", { reminders: json, base: JSON.stringify(reminders) });
      await invoke("refresh_scheduler");
      setReminders(updated);
      setStatus(tr("リマインダーを削除しました{pendingNote}", { pendingNote: pendingNote(result) }));
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- 通知スケジュール ---

  async function saveNotificationSchedules(schedules: NotificationSchedule[]) {
    try {
      const json = JSON.stringify(schedules);
      const result = await saveConfig("save_notification_schedules", { schedules: json, base: JSON.stringify(notificationSchedules) });
      setNotificationSchedules(schedules);
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- イベント通知設定 ---

  async function saveEventNotifConfig(config: EventNotificationConfig) {
    try {
      const json = JSON.stringify(config);
      const result = await saveConfig("save_event_notification_config", { configJson: json });
      // 保存している間に、ほかのリポジトリへ切り替えた時は、今の設定を置き換えない
      if (scopeNow.current === scope) setEventNotif({ scope, config });
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- ボード設定 ---

  async function saveBoardConfig(config: BoardConfig) {
    try {
      const json = JSON.stringify(config);
      const result = await saveConfig("save_board_config", { config: json });
      setBoardConfig(config);
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- 保存した見方（タスク一覧） ---

  async function saveSavedViews(views: SavedView[]) {
    try {
      const json = JSON.stringify(views);
      const result = await saveConfig("save_saved_views", { views: json, base: viewsRead.current });
      viewsRead.current = json;
      setSavedViews(views);
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- ニックネーム ---

  /** 自分のニックネームを登録する（空なら外す） */
  async function saveNickname(login: string, name: string) {
    try {
      const result = await saveConfig("save_nickname", { nickname: name });
      const names = Object.fromEntries(Object.entries(nicknames.names).filter(([who]) => who.toLowerCase() !== login.toLowerCase()));
      if (name) names[login] = name;
      cacheNicknames(owner, repo, names);
      rememberNickname(login, name);
      showNicknames(names, true);
      setStatus(result);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  /** 自分の Discord のユーザー ID を登録する（空なら外す。#589） */
  async function saveDiscordId(login: string, id: string) {
    try {
      const result = await saveConfig("save_discord_id", { id });
      const ids = Object.fromEntries(Object.entries(discordIds).filter(([who]) => who.toLowerCase() !== login.toLowerCase()));
      if (id) ids[login] = id;
      setDiscordIdState({ scope, ids });
      setStatus(result);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- 見積もりの単位 ---

  /** 見積もりの単位を変える（config/estimate.yaml に書いて GitHub に送る） */
  async function saveEstimateUnit(unit: EstimateUnit) {
    try {
      const result = await saveConfig("save_estimate_config", { config: JSON.stringify({ unit }) });
      setEstimateUnit(unit);
      setStatus(result as string);
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      throw e;
    }
  }

  // --- Discord Webhook ---

  // 送れなかったら、理由と直し方を画面に出す（送るのは操作の後なので、操作の結果とは別に届く）
  useEffect(() => {
    const off = listen<{ owner: string; repo: string; message: string }>("discord-failed", ({ payload }) => {
      if (`${payload.owner}/${payload.repo}` !== scopeNow.current) return;
      setStatus(tr("Discord への通知エラー: {why}", { why: translateMessage(payload.message) }));
    });
    return () => void off.then((stop) => stop()).catch(() => {});
  }, [setStatus]);

  return {
    routines, notificationSchedules, reminders, boardConfig, savedViews, estimateUnit, eventNotifConfig, eventNotifRead, nicknamesRead: nicknames.read, discordIds,
    loadRoutines, loadNotificationSchedules, loadReminders, loadBoardConfig, loadEventNotifConfig, loadSavedViews, loadEstimateConfig, loadMembers,
    clear, eventNotice, justSaved,
    saveRoutines, sendNotification, addReminder, removeReminder, saveNotificationSchedules, saveEventNotifConfig,
    saveBoardConfig, saveSavedViews, saveEstimateUnit, saveNickname, saveDiscordId,
  };
}
