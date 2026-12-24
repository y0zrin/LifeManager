// スマホの、下から出る板（#207）。絞り込み・並び・見せ方など、PC ではツールバーに並べているものをまとめて出す。
// 外を押す・Esc・戻るボタン（src/lib/back.ts が .m-sheet を見て Esc を送る）で閉じる。スマホの画面（1.1.1）では、下へ引いても閉じる
import { useEffect, useRef, type ReactNode, type TouchEvent } from "react";
import { createPortal } from "react-dom";
import { usePhone } from "../../hooks/usePhone";
import { isEscape } from "../../lib/keys";
import { tr } from "../../lib/i18n";

interface MobileSheetProps {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  /** 下の段（「すべて外す」「閉じる」など） */
  footer?: ReactNode;
  /** 見出しを切らずに、折り返して全部出す（コミットのメッセージなど） */
  wrapTitle?: boolean;
}

/** 開いている板（あとから開いたものが上）。Esc と戻るボタンでは、いちばん上の 1 枚だけを閉じる */
const opened: symbol[] = [];
/** この長さより下へ引いて離すと閉じる */
const DRAG_CLOSE = 60;

export function MobileSheet({ open, title, onClose, children, footer, wrapTitle }: MobileSheetProps) {
  const phone = usePhone();
  const sheetRef = useRef<HTMLDivElement>(null);
  const dragFrom = useRef<number | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  useEffect(() => {
    if (!open) return;
    const me = Symbol();
    opened.push(me);
    // 板の下にあるもの（Issue の詳細など）も Esc で閉じる作りなので、先に受け取って止める
    const onKey = (e: KeyboardEvent) => {
      if (!isEscape(e) || opened[opened.length - 1] !== me) return;
      e.stopImmediatePropagation();
      closeRef.current();
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      opened.splice(opened.indexOf(me), 1);
    };
  }, [open]);
  if (!open) return null;

  const pull = (e: TouchEvent) => (dragFrom.current === null ? 0 : Math.max(0, e.changedTouches[0].clientY - dragFrom.current));
  const drag = phone && {
    onTouchStart: (e: TouchEvent) => {
      dragFrom.current = e.touches[0].clientY;
    },
    onTouchMove: (e: TouchEvent) => {
      if (sheetRef.current) sheetRef.current.style.translate = `0 ${pull(e)}px`;
    },
    onTouchEnd: (e: TouchEvent) => {
      const far = pull(e) > DRAG_CLOSE;
      dragFrom.current = null;
      if (far) onClose();
      else if (sheetRef.current) sheetRef.current.style.translate = "";
    },
  };
  // 画面のいちばん外側に出す（画面の枠の中に置くと、下の帯やメモのボタンの下にもぐる）
  return createPortal(
    <div className="m-sheet-dim" onClick={onClose}>
      <div className={`m-sheet${wrapTitle ? " m-sheet--wrap" : ""}`} role="dialog" aria-label={title} ref={sheetRef} onClick={(e) => e.stopPropagation()}>
        <div className="m-sheet-grab" {...drag}>
          <div className="m-sheet-grip" aria-hidden="true" />
          <div className="m-sheet-head">
            <h3>{title}</h3>
            {!phone && <button type="button" className="btn-sm" onClick={onClose}>{tr("閉じる")}</button>}
          </div>
        </div>
        <div className="m-sheet-body">{children}</div>
        {footer && <div className="m-sheet-foot">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

/** 板の中の 1 項目（見出しと中身） */
export function SheetRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="m-sheet-row">
      <div className="m-sheet-label">{label}</div>
      <div className="m-sheet-ctrl">{children}</div>
    </div>
  );
}

/** 板の中の、押すと決まる 1 行（スマホの画面。on は今選んでいるもの） */
export function SheetOption({ icon, on, disabled, onClick, children, note }: { icon?: ReactNode; on?: boolean; disabled?: boolean; onClick: () => void; children: ReactNode; note?: ReactNode }) {
  return (
    <button type="button" className={`m-opt${on ? " on" : ""}`} aria-pressed={on} disabled={disabled} onClick={onClick}>
      <span className="m-opt-icon" aria-hidden="true">{icon}</span>
      <span className="m-opt-text">
        {children}
        {note && <small>{note}</small>}
      </span>
      {on && <span className="m-opt-check" aria-hidden="true">✓</span>}
    </button>
  );
}
