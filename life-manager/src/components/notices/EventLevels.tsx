/**
 * Discord に送るイベント（#587）: イベントごとに 送らない・送る・@everyone を選ぶ。選ぶと保存する。
 * PC は表、スマホは行を押すと下からパネルが出る
 */
import { useEffect, useRef, useState } from "react";
import { usePhone } from "../../hooks/usePhone";
import { tr } from "../../lib/i18n";
import { callsPeople, levelOf, NOTICE_LEVELS, TASK_EVENTS, TEAM_EVENTS, withCalls, withLevel, type EventConfigRead, type NoticeLevel } from "../../lib/noticeLevels";
import { EVENT_TYPE_LABELS, type EventNotificationConfig, type EventType } from "../../lib/types";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { Switch } from "../common/Seg";

const LABEL: Record<NoticeLevel, string> = { off: tr("送らない"), on: tr("送る"), everyone: "@everyone" };
const ICON: Record<NoticeLevel, string> = { off: "🚫", on: "💬", everyone: "📣" };

/** 続けて選んでいる間は保存を待つ（保存のたびに、リポジトリに 1 つコミットが増える） */
const SAVE_AFTER = 1200;

interface EventLevelsProps {
  config: EventNotificationConfig | null;
  read: EventConfigRead;
  /** ローカルのプロジェクト（プルリク・リリースなどがない） */
  local?: boolean;
  onSave: (config: EventNotificationConfig) => Promise<void>;
  /** 担当・返事・レビューの相手を @ で呼ぶ設定に出す、ID を登録した人の数（ローカルのプロジェクトでは渡さない。#589） */
  calls?: { registered: number; members: number; onRegister?: () => void };
}

export function EventLevels({ config, read, local, onSave, calls }: EventLevelsProps) {
  const phone = usePhone();
  const [draft, setDraft] = useState<EventNotificationConfig | null>(null);
  const [picking, setPicking] = useState<EventType | null>(null);
  // まだ保存していない変更。選んだ時のリポジトリに保存する（待っている間に切り替えても、ほかのリポジトリに書かない）
  const waiting = useRef<{ timer: number; save: () => void } | null>(null);

  const flush = () => {
    const w = waiting.current;
    waiting.current = null;
    if (!w) return;
    window.clearTimeout(w.timer);
    w.save();
  };
  useEffect(() => flush, []);

  const choose = (event: EventType, level: NoticeLevel) => change(withLevel(draft ?? config, event, level));

  function change(next: EventNotificationConfig) {
    setDraft(next);
    if (waiting.current) window.clearTimeout(waiting.current.timer);
    // 保存できなかったら、保存してある設定の表示に戻す（理由は onSave が出す）
    const save = () => void onSave(next).catch(() => {}).finally(() => setDraft((d) => (d === next ? null : d)));
    waiting.current = { timer: window.setTimeout(flush, SAVE_AFTER), save };
  }

  const shown = draft ?? config;
  const groups: [string, EventType[]][] = [
    [tr("タスク"), TASK_EVENTS],
    [tr("チーム"), local ? TEAM_EVENTS.filter((e) => e === "milestone_cleared") : TEAM_EVENTS],
  ];

  // 読めていないのに既定の値を出すと、今の設定に見えるので、出さない
  if (read === "loading") return <p className="ev-wait">{tr("読み込んでいます…")}</p>;
  if (read !== "ok") return <p className="ev-wait">{tr("⚠️ イベントの設定を読めませんでした: {why}", { why: read.error })}</p>;

  const callRow = calls && (
    <div className="ev-calls">
      <Switch on={callsPeople(shown)} label={tr("担当、返事、レビューの相手を @ で呼ぶ")} onChange={(on) => change(withCalls(draft ?? config, on))} />
      <span className="ev-calls-main">{tr("担当、返事、レビューの相手を @ で呼ぶ")}</span>
      <span className="ev-calls-count">{tr("Discord で呼べる人 {n} / {all}", { n: calls.registered, all: calls.members })}</span>
      {calls.onRegister && <button type="button" className="btn-sm" onClick={calls.onRegister}>{tr("自分を登録")}</button>}
    </div>
  );

  if (phone) {
    return (
      <>{callRow}<div className="ev-groups">
        {groups.map(([name, events]) => (
          <section key={name}>
            <h4>{name}</h4>
            {events.map((e) => {
              const level = levelOf(shown, e);
              return (
                <button key={e} type="button" className="ev-row" onClick={() => setPicking(e)}>
                  <span>{EVENT_TYPE_LABELS[e]}</span>
                  <span className={`ev-pill ${level}`}>{LABEL[level]} ▾</span>
                </button>
              );
            })}
          </section>
        ))}
        <MobileSheet open={picking !== null} title={picking ? EVENT_TYPE_LABELS[picking] : ""} onClose={() => setPicking(null)}>
          {picking &&
            NOTICE_LEVELS.map((l) => (
              <SheetOption key={l} icon={ICON[l]} on={levelOf(shown, picking) === l} note={l === "everyone" ? tr("チャンネルの全員を呼ぶ") : undefined} onClick={() => { choose(picking, l); setPicking(null); }}>
                {LABEL[l]}
              </SheetOption>
            ))}
        </MobileSheet>
      </div></>
    );
  }

  return (
    <>{callRow}<div className="ev-groups">
      {groups.map(([name, events]) => (
        <section key={name}>
          <div className="ev-row ev-head">
            <h4>{name}</h4>
            {NOTICE_LEVELS.map((l) => (
              <span key={l} title={l === "everyone" ? tr("チャンネルの全員を呼ぶ") : undefined}>{LABEL[l]}</span>
            ))}
          </div>
          {events.map((e) => {
            const level = levelOf(shown, e);
            return (
              <div key={e} className="ev-row" role="radiogroup" aria-label={EVENT_TYPE_LABELS[e]}>
                <span className={level === "off" ? "ev-off" : undefined}>{EVENT_TYPE_LABELS[e]}</span>
                {NOTICE_LEVELS.map((l) => (
                  <label key={l} className={`ev-pick ${l}`}>
                    <input type="radio" name={`ev-${e}`} checked={level === l} aria-label={LABEL[l]} onChange={() => choose(e, l)} />
                  </label>
                ))}
              </div>
            );
          })}
        </section>
      ))}
    </div></>
  );
}
