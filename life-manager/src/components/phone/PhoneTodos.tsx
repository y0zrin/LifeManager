// スマホ: あなたがすること（メニューとヒストリー）。押すと、そのタスク・プルリク・実行を開く
import { commentPreview } from "../../lib/help";
import { isRef, personText, type Part, type Todo } from "../../lib/activity";
import { tr } from "../../lib/i18n";

/** 出来事・することの文。番号と人の名前は太字（行ごと押せるので、番号だけを押す所は作らない） */
export function PartsText({ parts }: { parts: Part[] }) {
  return parts.map((p, i) =>
    typeof p === "string" ? <span key={i}>{p}</span> : isRef(p) ? <b key={i}>#{p.number}{p.title ? ` ${p.title}` : ""}</b> : p.kind === "actor" ? <b key={i}>{personText(p)}</b> : <span key={i}>{personText(p)}</span>,
  );
}

export type OpenTodo = (target: Todo["target"]) => void;

export function PhoneTodos({ todos, ready, onOpen, onDismiss, when }: { todos: Todo[]; ready: boolean; onOpen: OpenTodo; onDismiss?: (key: string) => void; when?: (at: string) => string }) {
  if (todos.length === 0) return <p className="ph-empty">{ready ? tr("今はありません") : tr("読み込んでいます…")}</p>;
  return (
    <>
      {todos.map((t) => (
        <div key={t.key} className="ph-li">
          <span className="ph-li-icon" aria-hidden="true">{t.icon}</span>
          <button type="button" className="ph-li-main" onClick={() => onOpen(t.target)}>
            <span className="ph-clamp"><PartsText parts={t.parts} /></span>
            {(t.detail || (when && t.at)) && (
              <span className="ph-sub">{[when && t.at ? when(t.at) : "", t.detail ? `「${commentPreview(t.detail).slice(0, 80)}」` : ""].filter(Boolean).join("　")}</span>
            )}
          </button>
          {onDismiss && <button type="button" className="ph-li-x" aria-label={tr("見た")} onClick={() => onDismiss(t.key)}>×</button>}
        </div>
      ))}
    </>
  );
}
