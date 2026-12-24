// スマホのヒストリーの「あなた」: 上に今日の数（見るだけ）、中にあなたがすることと終えたタスク、下に「今日はここまで」と切り替え
import type { ReactNode } from "react";
import type { Todo } from "../../lib/activity";
import { ago } from "../../lib/pulls";
import { tr } from "../../lib/i18n";
import { useToday, type TodayProps } from "../common/TodayCard";
import { PhoneBar, PhoneBtn, PhoneRow } from "./PhoneBar";
import { PhoneTodos, type OpenTodo } from "./PhoneTodos";

interface PhoneMineProps {
  today: TodayProps;
  todos: Todo[];
  ready: boolean;
  onOpen: OpenTodo;
  onDismiss: (key: string) => void;
  /** 読み直すボタンと、「あなた」「チーム」の切り替えの段（ActivityView が作る） */
  reload: ReactNode;
  tabs: ReactNode;
}

type Today = ReturnType<typeof useToday>;

/** 今日の数（見るだけ） */
export function TodayNums({ done, commits, finished }: Pick<Today, "done" | "commits" | "finished">) {
  return (
    <div className="ph-panel ph-top">
      <span className="ph-top-line ph-top-h">{finished ? tr("🌙 おつかれさまでした") : tr("☀️ 今日のあなた")}</span>
      <span><b>{done.length}</b> {tr("終えたタスク")}</span>
      {commits !== null && <span><b>{commits}</b> {tr("コミット")}</span>}
    </div>
  );
}

export function DoneToday({ done, onOpen }: { done: Today["done"]; onOpen: (n: number) => void }) {
  if (done.length === 0) return null;
  return (
    <div className="ph-panel">
      <h3 className="ph-title">{tr("今日終えたタスク")}<span className="ph-title-n">{done.length}</span></h3>
      {done.map((i) => (
        <div key={i.number} className="ph-li">
          <span className="ph-li-icon" aria-hidden="true">✓</span>
          <button type="button" className="ph-li-main" onClick={() => onOpen(i.number)}>
            <span className="ph-clamp">{i.title}</span>
            <span className="ph-sub">#{i.number}</span>
          </button>
        </div>
      ))}
    </div>
  );
}

/** 「今日はここまで」。押した後は「日誌を書く」 */
export function FinishDay({ finished, finishDay, onOpenJournal }: Pick<Today, "finished" | "finishDay"> & { onOpenJournal: () => void }) {
  return finished ? (
    <PhoneBtn size="wide" onClick={onOpenJournal}>{tr("📓 日誌を書く")}</PhoneBtn>
  ) : (
    <PhoneBtn size="wide" onClick={(e) => finishDay(e.currentTarget)}>{tr("🌙 今日はここまで")}</PhoneBtn>
  );
}

export function PhoneMine({ today, todos, ready, onOpen, onDismiss, reload, tabs }: PhoneMineProps) {
  const { done, commits, finished, finishDay } = useToday(today);
  return (
    <>
      <TodayNums done={done} commits={commits} finished={finished} />
      <div className="ph-panel">
        <h3 className="ph-title">{tr("あなたがすること")}<span className="ph-title-n">{todos.length}</span></h3>
        <PhoneTodos todos={todos} ready={ready} onOpen={onOpen} onDismiss={onDismiss} when={ago} />
      </div>
      <DoneToday done={done} onOpen={today.onOpenIssue} />
      <PhoneBar>
        <PhoneRow>
          <FinishDay finished={finished} finishDay={finishDay} onOpenJournal={today.onOpenJournal} />
          {reload}
        </PhoneRow>
        {tabs}
      </PhoneBar>
    </>
  );
}
