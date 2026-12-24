// スマホのタスク一覧の、下の段とパネル: メモ・検索・自分/全員・絞り込み・＋。「選んでまとめて変える」の間は、選んだ数と「変える」
import { useState, type ReactNode } from "react";
import { MobileSheet, SheetOption, SheetRow } from "../common/MobileSheet";
import { TaskFilterGroups, clearAll, filterCount, type TaskFilterProps } from "../common/TaskFilterButton";
import { GROUP_LABELS, SORT_LABELS, type GroupKey, type ListMode, type SortKey } from "../../lib/taskList";
import { openCreate } from "../../lib/create";
import { isEnter } from "../../lib/keys";
import { tr, trx } from "../../lib/i18n";
import { searchKey } from "../../lib/searchKey";
import { FilterIcon, PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "./PhoneBar";

interface PhoneTaskBarProps {
  search: string;
  onSearch: (q: string) => void;
  /** 番号で探した時: 一覧にないタスク・プルリクも開く */
  onOpenNumber: (n: number) => void;
  filter: TaskFilterProps;
  /** 今の絞り込みに当てはまる数 */
  count: number;
  sort: SortKey;
  onSort: (v: SortKey) => void;
  group: GroupKey;
  onGroup: (v: GroupKey) => void;
  mode: ListMode;
  onMode: (v: ListMode) => void;
  savedViews: ReactNode;
  onRefresh: () => void;
  picking: boolean;
  onPick: () => void;
  onQuitPick: () => void;
  onPickAll: () => void;
  pickedCount: number;
  busy: string | null;
  /** まとめて変える欄（BulkBar） */
  bulk: (close: () => void) => ReactNode;
}

type Sheet = "search" | "filter" | "view" | "bulk" | null;

export function PhoneTaskBar(p: PhoneTaskBarProps) {
  const [sheet, setSheet] = useState<Sheet>(null);
  const close = () => setSheet(null);
  const f = p.filter;
  // 自分/全員 は段で選ぶので、「自分」は絞り込みに数えない
  const mine = !!f.currentUser && f.assignee === f.currentUser;
  const filtered = filterCount(f) - (mine ? 1 : 0);
  const number = /^#?(\d+)$/.exec(searchKey(p.search).trim())?.[1];

  return (
    <>
      <PhoneBar>
        {p.picking ? (
          <PhoneRow>
            <PhoneBtn size="icon" aria-label={tr("やめる")} disabled={!!p.busy} onClick={p.onQuitPick}>×</PhoneBtn>
            <span className="phone-row-text">{p.busy ?? trx("<0>{count}</0> 件を選択中", { count: p.pickedCount }, [<b />])}</span>
            <PhoneBtn disabled={!!p.busy} onClick={p.onPickAll}>{tr("全部選ぶ")}</PhoneBtn>
            <PhoneBtn className="go" disabled={!!p.busy || p.pickedCount === 0} onClick={() => setSheet("bulk")}>{tr("変える…")}</PhoneBtn>
          </PhoneRow>
        ) : (
          <PhoneRow memo>
            {p.search ? (
              <>
                <PhoneBtn size="wide" on className="left" aria-label={tr("検索")} onClick={() => setSheet("search")}>
                  <span aria-hidden="true">🔍</span>
                  <span className="phone-btn-text">{p.search}</span>
                </PhoneBtn>
                <PhoneBtn size="icon" aria-label={tr("検索をやめる")} onClick={() => p.onSearch("")}>×</PhoneBtn>
              </>
            ) : (
              <>
                <PhoneBtn size={f.currentUser ? "icon" : "wide"} aria-label={tr("検索")} onClick={() => setSheet("search")}>🔍</PhoneBtn>
                {f.currentUser && (
                  <PhoneSeg label={tr("担当者")} value={mine ? "me" : f.assignee ? null : "all"} items={[{ key: "me", label: tr("自分") }, { key: "all", label: tr("全員") }]}
                    onChange={(k) => f.onAssigneeChange(k === "me" ? f.currentUser : "")} />
                )}
              </>
            )}
            <PhoneBtn size="icon" on={filtered > 0} aria-label={tr("絞り込み")} onClick={() => setSheet("filter")}><FilterIcon /></PhoneBtn>
            <PhoneBtn size="icon" aria-label={tr("タスクを作る")} onClick={() => openCreate()}>＋</PhoneBtn>
          </PhoneRow>
        )}
      </PhoneBar>

      <MobileSheet open={sheet === "search"} title={tr("検索")} onClose={close}>
        <div className="m-form">
          <input className="m-field" autoFocus value={p.search} placeholder={tr("題・本文・番号")} aria-label={tr("検索")} enterKeyHint="search"
            onChange={(e) => p.onSearch(e.target.value)} onKeyDown={(e) => isEnter(e) && close()} />
          <div className="m-form-row">
            <button type="button" className="m-sub" onClick={() => { p.onSearch(""); close(); }}>{tr("検索をやめる")}</button>
            {number ? (
              <button type="button" className="m-go" onClick={() => { p.onSearch(""); close(); p.onOpenNumber(Number(number)); }}>{tr("#{number} を開く", { number })}</button>
            ) : (
              <button type="button" className="m-go" onClick={close}>{trx("{length} 件を見る", { length: p.count })}</button>
            )}
          </div>
        </div>
      </MobileSheet>

      <MobileSheet open={sheet === "filter"} title={tr("絞り込み")} onClose={close}
        footer={
          <>
            <button type="button" className="m-sub" disabled={filterCount(f) === 0} onClick={() => clearAll(f)}>{tr("すべて外す")}</button>
            <button type="button" className="m-go" onClick={close}>{trx("{length} 件を見る", { length: p.count })}</button>
          </>
        }>
        <TaskFilterGroups {...f} />
        <div className="m-sheet-line" />
        <SheetOption icon="↕️" onClick={() => setSheet("view")}>{tr("並び・まとめる・見せ方")}</SheetOption>
        <SheetOption icon="☑️" onClick={() => { close(); p.onPick(); }}>{tr("選んでまとめて変える")}</SheetOption>
        <SheetOption icon="🔄" onClick={() => { close(); p.onRefresh(); }}>{tr("読み直す")}</SheetOption>
      </MobileSheet>

      <MobileSheet open={sheet === "view"} title={tr("並び・まとめる・見せ方")} onClose={close}>
        <SheetRow label={tr("並び")}>
          <select value={p.sort} className="m-field" aria-label={tr("並び")} onChange={(e) => p.onSort(e.target.value as SortKey)}>
            {(Object.keys(SORT_LABELS) as SortKey[]).map((k) => <option key={k} value={k}>{SORT_LABELS[k]}</option>)}
          </select>
        </SheetRow>
        <SheetRow label={tr("まとめる")}>
          <select value={p.group} className="m-field" aria-label={tr("まとめる")} onChange={(e) => p.onGroup(e.target.value as GroupKey)}>
            {(Object.keys(GROUP_LABELS) as GroupKey[]).map((k) => <option key={k} value={k}>{GROUP_LABELS[k]}</option>)}
          </select>
        </SheetRow>
        <SheetRow label={tr("見せ方")}>
          <PhoneSeg label={tr("見せ方")} value={p.mode} items={[{ key: "card", label: tr("カード") }, { key: "table", label: tr("表") }]} onChange={p.onMode} />
        </SheetRow>
        <SheetRow label={tr("保存した見方")}>{p.savedViews}</SheetRow>
      </MobileSheet>

      <MobileSheet open={sheet === "bulk"} title={tr("{count} 件を変える", { count: p.pickedCount })} onClose={close}>{p.bulk(close)}</MobileSheet>
    </>
  );
}
