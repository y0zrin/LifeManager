// Discord に送るイベントの設定（#587。config/notifications.yaml の event_notifications）。イベントごとに 送らない・送る・@everyone。
// 送る = channels に "discord"、@everyone = "discord" と "everyone"。前のバージョンが保存し直しても消えないように、新しい項目は作らない
import type { EventNotificationConfig, EventType } from "./types";

export type NoticeLevel = "off" | "on" | "everyone";
export const NOTICE_LEVELS: NoticeLevel[] = ["off", "on", "everyone"];

/** 設定を読めたか（読めていない間は変えられない） */
export type EventConfigRead = "loading" | "ok" | { error: string };

/** 設定していないイベントの既定。前のバージョンで保存した設定にない、新しいイベントにも使う */
const DEFAULT_LEVELS: Record<EventType, NoticeLevel> = {
  issue_created: "on",
  issue_closed: "on",
  issue_reopened: "on",
  comment_added: "on",
  status_changed: "on",
  routine_created: "on",
  issue_promoted: "off",
  todo_toggled: "off",
  issue_updated: "off",
  help_asked: "everyone",
  help_done: "on",
  pull: "on",
  review: "on",
  release: "on",
  milestone_cleared: "on",
};

/** 設定の画面に並べる順 */
export const TASK_EVENTS: EventType[] = ["issue_created", "issue_closed", "issue_reopened", "comment_added", "status_changed", "routine_created", "issue_promoted", "todo_toggled", "issue_updated"];
export const TEAM_EVENTS: EventType[] = ["help_asked", "help_done", "pull", "review", "release", "milestone_cleared"];

export function levelOf(config: EventNotificationConfig | null, event: EventType): NoticeLevel {
  // 1.2 までは、全部を止める「有効」のチェックがあった
  if (config && !config.enabled) return "off";
  const entry = config?.events?.[event];
  if (!entry) return DEFAULT_LEVELS[event];
  if (!entry.enabled || !entry.channels?.includes("discord")) return "off";
  return entry.channels.includes("everyone") ? "everyone" : "on";
}

/** 担当・返事・レビューの相手を @ で呼ぶか（#589）。events の中に置くと、1.2 が保存し直しても消えない */
const CALLS = "mention";

export function callsPeople(config: EventNotificationConfig | null): boolean {
  if (config && !config.enabled) return false;
  return config?.events?.[CALLS]?.enabled ?? true;
}

export function withCalls(config: EventNotificationConfig | null, on: boolean): EventNotificationConfig {
  const next = withLevel(config, TASK_EVENTS[0], levelOf(config, TASK_EVENTS[0]));
  return { ...next, events: { ...next.events, [CALLS]: { enabled: on, channels: ["discord"] } } };
}

/** 1 つのイベントを変えた設定。ほかのイベントは今の動きのまま書く（既定が変わっても、チームの設定は変わらない） */
export function withLevel(config: EventNotificationConfig | null, event: EventType, level: NoticeLevel): EventNotificationConfig {
  const entry = (l: NoticeLevel) => ({ enabled: l !== "off", channels: l === "everyone" ? ["discord", "everyone"] : ["discord"] });
  const events = { ...config?.events };
  for (const e of [...TASK_EVENTS, ...TEAM_EVENTS]) events[e] = entry(e === event ? level : levelOf(config, e));
  // 全部を止めていた設定から 1 つを変えた時に、相手を呼ぶ方まで始まらないように
  if (!callsPeople(config)) events[CALLS] = entry("off");
  return { enabled: true, os_for_own_actions: false, events };
}
