import { useCallback, useLayoutEffect, useState } from "react";
import { applyStageMotion, applyTheme, isTheme, type Theme } from "../lib/theme";
import { isMobile } from "../lib/platform";
import { DEFAULT_BAR_COLORS, type GanttBarColors } from "../lib/ganttTypes";
import { MILESTONE_BARS, type MilestoneBar } from "../lib/milestoneStage";
import { NOTICE_CORNERS, NOTICE_SWITCHES, type NoticeCorner, type QuietTime } from "../lib/notices";

/** 全体図でのブランチの見せ方。線 = ブランチごとに 1 本、ラベル = Sourcetree と同じくコミットの横に名前を付ける */
export type BranchStyle = "label" | "line";

/** サイドバーを置く場所（上・下は横に並んだ帯になる） */
export type SidebarPosition = "left" | "right" | "top" | "bottom";

export const SIDEBAR_POSITIONS: SidebarPosition[] = ["left", "right", "top", "bottom"];

/** メモのボタン（📝）を置く所。bar は上のバーの 🔔 の隣（PC だけ）、hidden はボタンを出さない（Ctrl+M だけで開く） */
export type MemoButtonPosition = "bar" | "top-right" | "bottom-right" | "top-left" | "bottom-left" | "hidden";

export const MEMO_BUTTON_POSITIONS: MemoButtonPosition[] = ["bar", "top-right", "bottom-right", "top-left", "bottom-left", "hidden"];

/** 画面の動き。ふつう = 動いた向きで種類を変える（縦・横・奥行き）、少なめ = うすく出るだけ */
export type MotionLevel = "normal" | "reduced";

export interface DisplaySettings {
  branchStyle: BranchStyle;
  sidebarPosition: SidebarPosition;
  memoButton: MemoButtonPosition;
  motion: MotionLevel;
  /** テーマ（黒板・ホワイトボード・クエスト）。ボードと、その下の机もテーマのものになる */
  theme: Theme;
  /** ガントの帯の色 */
  ganttColors: GanttBarColors;
  /** マイルストーンのバー: テーマに合わせる（クエストは HP）・達成率（のびる）・HP（減る） */
  milestoneBar: MilestoneBar;
  /** 通知の窓を出す角（off = 窓を出さず、アプリの中だけ）。PC だけ */
  noticeCorner: NoticeCorner;
  /** 止めている、自分への通知の種類（NOTICE_SWITCHES の key） */
  mutedNotices: string[];
  /** 通知の窓を出さない時間。その間に届いた通知は 🔔 のりれきに残る */
  quietTime: QuietTime;
  /** × を押したとき、インジケーター（タスクトレイ）に残す（はじめはこれ）か、終了する。PC だけ */
  closeToTray: boolean;
  /** 背景（テーマの粒: チョークの粉・花びら・雪 など）を動かす（はじめはこれ）。画面の動きが少なめ・スマホでは止める */
  stageMotion: boolean;
  /** マイルストーンを達成したときに、お祝いの音を鳴らす（#231。はじめは鳴らさない） */
  celebrationSound: boolean;
}

const STORAGE_KEY = "display-settings";
/** 保存した設定の形。2 = メモのボタンのはじめの場所が、左下から上のバーになった後（#607） */
const SAVED_FORM = 2;
const DEFAULTS: DisplaySettings = {
  branchStyle: "label",
  sidebarPosition: "left",
  // スマホは右下（親指が届き、中身の大事な左側にかぶらない。#205）
  memoButton: isMobile ? "bottom-right" : "bar",
  motion: "normal",
  theme: "chalk",
  ganttColors: DEFAULT_BAR_COLORS,
  milestoneBar: "auto",
  noticeCorner: "top-right",
  mutedNotices: [],
  quietTime: { on: false, from: "22:00", to: "08:00" },
  closeToTray: true,
  stageMotion: true,
  celebrationSound: false,
};
// 前は、ボード・ガントの画面ごとに覚えていた（はじめて読むときは、その値を引き継ぐ。ボードの見た目は、そのままテーマになる）
const OLD_BOARD_LOOK_KEY = "board-look";
const OLD_GANTT_COLORS_KEY = "gantt-bar-colors";

/** 帯の色。#rrggbb でないものは、はじめの色にする */
function loadGanttColors(saved: unknown): GanttBarColors {
  let src = saved;
  if (!src || typeof src !== "object") {
    try {
      src = JSON.parse(localStorage.getItem(OLD_GANTT_COLORS_KEY) ?? "null");
    } catch {
      src = null;
    }
  }
  const colors = { ...DEFAULT_BAR_COLORS };
  if (!src || typeof src !== "object") return colors;
  for (const key of Object.keys(colors) as (keyof GanttBarColors)[]) {
    const v = (src as Record<string, unknown>)[key];
    if (typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v)) colors[key] = v;
  }
  return colors;
}

function loadQuietTime(saved: unknown): QuietTime {
  const q = (saved ?? {}) as Partial<QuietTime>;
  const time = (v: unknown, other: string) => (typeof v === "string" && /^([01]\d|2[0-3]):[0-5]\d$/.test(v) ? v : other);
  return { on: q.on === true, from: time(q.from, DEFAULTS.quietTime.from), to: time(q.to, DEFAULTS.quietTime.to) };
}

/**
 * メモのボタンの場所。前は左下がはじめの場所で、一覧に重なっていたので、左下のままの PC は上のバーに移す（#607）。
 * 前の保存では「はじめのまま」と「自分で左下を選んだ」を見分けられない。移した後に左下を選び直したら、そのまま使う
 */
export function memoButtonFrom(saved: { memoButton?: unknown; form?: unknown }, mobile: boolean): MemoButtonPosition {
  const at = saved.memoButton as MemoButtonPosition;
  if (!MEMO_BUTTON_POSITIONS.includes(at)) return mobile ? "bottom-right" : "bar";
  if (mobile) return at === "bar" ? "bottom-right" : at;
  return at === "bottom-left" && !(Number(saved.form) >= 2) ? "bar" : at;
}

/** 保存してある表示の設定（起動のはじめにテーマを当てるのにも使う） */
export function loadDisplaySettings(): DisplaySettings {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    return {
      branchStyle: saved.branchStyle === "line" ? "line" : DEFAULTS.branchStyle,
      sidebarPosition: SIDEBAR_POSITIONS.includes(saved.sidebarPosition) ? saved.sidebarPosition : DEFAULTS.sidebarPosition,
      memoButton: memoButtonFrom(saved, isMobile),
      motion: saved.motion === "reduced" ? "reduced" : DEFAULTS.motion,
      theme: [saved.theme, saved.boardLook, localStorage.getItem(OLD_BOARD_LOOK_KEY)].find(isTheme) ?? DEFAULTS.theme,
      ganttColors: loadGanttColors(saved.ganttColors),
      milestoneBar: MILESTONE_BARS.includes(saved.milestoneBar) ? saved.milestoneBar : DEFAULTS.milestoneBar,
      noticeCorner: NOTICE_CORNERS.includes(saved.noticeCorner) ? saved.noticeCorner : DEFAULTS.noticeCorner,
      mutedNotices: Array.isArray(saved.mutedNotices) ? NOTICE_SWITCHES.map((s) => s.key).filter((k) => saved.mutedNotices.includes(k)) : DEFAULTS.mutedNotices,
      quietTime: loadQuietTime(saved.quietTime),
      closeToTray: typeof saved.closeToTray === "boolean" ? saved.closeToTray : DEFAULTS.closeToTray,
      stageMotion: typeof saved.stageMotion === "boolean" ? saved.stageMotion : DEFAULTS.stageMotion,
      celebrationSound: typeof saved.celebrationSound === "boolean" ? saved.celebrationSound : DEFAULTS.celebrationSound,
    };
  } catch {
    return DEFAULTS;
  }
}

/** 背景を動かすか（設定で止めた・画面の動きが少なめ・スマホ では止める） */
export function stageMoves(s: DisplaySettings): boolean {
  return s.stageMotion && s.motion === "normal" && !isMobile;
}

/** 表示の設定（この PC のこのアプリだけの好みなので、ブラウザの保存領域に置く） */
export function useDisplaySettings() {
  const [settings, setSettings] = useState<DisplaySettings>(loadDisplaySettings);

  // テーマを画面全体に当てる（描く前に当てて、前のテーマの色が一瞬出ないようにする）
  useLayoutEffect(() => {
    applyTheme(settings.theme);
  }, [settings.theme]);

  // 背景の動き（画面の動きが少なめ・スマホでは止める）
  useLayoutEffect(() => {
    applyStageMotion(stageMoves(settings));
  }, [settings]);

  const update = useCallback((patch: Partial<DisplaySettings>) => {
    setSettings((prev) => {
      const next = { ...prev, ...patch };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, form: SAVED_FORM }));
      } catch {
        // 保存できなくても表示は切り替わる
      }
      return next;
    });
  }, []);

  return { settings, update };
}
