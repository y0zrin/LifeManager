// スマホのルーチン: 上に数（見るだけ）、中にルーチン（押すと編集と削除）、下に追加と更新。追加と編集は、下から出るパネル
import { useRef, useState, type ReactNode } from "react";
import type { Routine } from "../../lib/types";
import { snack } from "../../lib/snack";
import { joinNames, labelText, tr, weekdayName } from "../../lib/i18n";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { PhoneBar, PhoneBtn, PhoneRow } from "./PhoneBar";

interface PhoneRoutinesProps {
  routines: Routine[];
  /** 繰り返しの文（毎週金曜日 など）と、期間 */
  when: (routine: Routine) => string;
  /** 編集・追加のパネルを開いているか */
  editing: boolean;
  isNew: boolean;
  busy: boolean;
  onAdd: () => void;
  onEdit: (index: number) => void;
  onCloseForm: () => void;
  onSave: (routines: Routine[]) => Promise<void>;
  onRefresh: () => Promise<void>;
  /** 追加・編集の欄（RoutinesView が作る） */
  form: ReactNode;
  /** パネルの下の段（保存のボタン） */
  footer: ReactNode;
}

export function PhoneRoutines({ routines, when, editing, isNew, busy, onAdd, onEdit, onCloseForm, onSave, onRefresh, form, footer }: PhoneRoutinesProps) {
  const [picked, setPicked] = useState<number | null>(null);
  // 「元に戻す」は、消した後の一覧に足して保存する
  const now = useRef({ routines, onSave });
  now.current = { routines, onSave };
  const target = picked === null ? null : routines[picked] ?? null;

  function remove(index: number) {
    const gone = routines[index];
    setPicked(null);
    onSave(routines.filter((_, i) => i !== index)).then(
      () => snack({
        text: tr("「{name}」を削除しました", { name: gone.name }),
        same: tr("{0}を保存しました", { 0: tr("ルーチン設定") }),
        undo: () => {
          const list = now.current.routines;
          now.current.onSave([...list.slice(0, index), gone, ...list.slice(index)]).catch(() => {});
        },
      }),
      () => {
        // 保存できなかった時は、結果の文（エラー）が出る
      },
    );
  }

  return (
    <div className="phone-page">
      <div className="ph-panel ph-top"><span><b>{routines.length}</b> {tr("ルーチン")}</span></div>
      <div className="ph-panel">
        {routines.map((r, i) => {
          const labels = r.issue.labels.filter((l) => l !== "種別:ルーチン").map(labelText);
          return (
            <div key={i} className="ph-li">
              <span className="ph-li-icon" aria-hidden="true">🔄</span>
              <button type="button" className="ph-li-main" onClick={() => setPicked(i)}>
                <b>{r.name}</b>
                <span className="ph-sub ph-sub--main">{when(r)}</span>
                {r.issue.title !== r.name && <span className="ph-sub">→ {r.issue.title}</span>}
                {r.issue.body && <span className="ph-sub">{r.issue.body.replace(/\s+/g, " ")}</span>}
                {(labels.length > 0 || r.auto_close) && (
                  <span className="ph-sub">{[labels.length > 0 && joinNames(labels), r.auto_close && tr("自動クローズ: {auto_close}", { auto_close: r.auto_close })].filter(Boolean).join("　")}</span>
                )}
              </button>
              <span className="ph-li-go" aria-hidden="true">›</span>
            </div>
          );
        })}
        {routines.length === 0 && <p className="ph-empty ph-empty--only">{tr("ルーチンが設定されていません")}</p>}
      </div>

      <PhoneBar>
        <PhoneRow memo>
          <PhoneBtn size="wide" disabled={busy} onClick={onAdd}>{tr("+ ルーチン追加")}</PhoneBtn>
          <PhoneBtn size="icon" aria-label={tr("更新")} disabled={busy} onClick={() => void onRefresh()}>↻</PhoneBtn>
        </PhoneRow>
      </PhoneBar>

      <MobileSheet open={target !== null} title={target?.name ?? ""} onClose={() => setPicked(null)}>
        <SheetOption icon="✏️" onClick={() => { const i = picked!; setPicked(null); onEdit(i); }}>{tr("編集")}</SheetOption>
        <SheetOption icon="🗑️" onClick={() => remove(picked!)}>{tr("削除")}</SheetOption>
      </MobileSheet>
      <MobileSheet open={editing} title={isNew ? tr("ルーチンを追加") : tr("ルーチンを編集")} onClose={onCloseForm} footer={footer}>{form}</MobileSheet>
    </div>
  );
}

const WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** 曜日を選ぶ欄（1 週間を 1 行に） */
export function PhoneWeekdays({ value, onToggle }: { value: string[]; onToggle: (day: string) => void }) {
  return (
    <div className="ph-weekdays" role="group" aria-label={tr("曜日")}>
      {WEEKDAYS.map((d, i) => (
        <button key={d} type="button" className={value.includes(d) ? "on" : undefined} aria-pressed={value.includes(d)} onClick={() => onToggle(d)}>{weekdayName((i + 1) % 7)}</button>
      ))}
    </div>
  );
}
