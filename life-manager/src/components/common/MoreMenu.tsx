/** 「⋯」を押すと出る操作の一覧。PC はボタンの下、スマホは下から出る */
import { useCallback, useRef, useState } from "react";
import { useDismiss } from "../../hooks/useDismiss";
import { usePhone } from "../../hooks/usePhone";
import { tr } from "../../lib/i18n";
import { MobileSheet, SheetOption } from "./MobileSheet";

export interface MoreItem {
  icon: string;
  label: string;
  onClick: () => void;
}

export function MoreMenu({ title, items, disabled }: { title: string; items: MoreItem[]; disabled?: boolean }) {
  const phone = usePhone();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  const close = useCallback(() => setOpen(false), []);
  useDismiss(ref, open && !phone, close);
  if (items.length === 0) return null;
  const pick = (item: MoreItem) => () => {
    close();
    item.onClick();
  };
  return (
    <span className="more-menu" ref={ref}>
      <button type="button" className="btn-sm" disabled={disabled} aria-haspopup="menu" aria-expanded={open} aria-label={tr("ほかの操作")} onClick={() => setOpen(!open)}>⋯</button>
      {phone ? (
        <MobileSheet open={open} title={title} onClose={close}>
          {items.map((item) => <SheetOption key={item.label} icon={item.icon} onClick={pick(item)}>{item.label}</SheetOption>)}
        </MobileSheet>
      ) : open && (
        <div className="more-menu-pop" role="menu">
          {items.map((item) => <button key={item.label} type="button" role="menuitem" onClick={pick(item)}><span aria-hidden="true">{item.icon}</span> {item.label}</button>)}
        </div>
      )}
    </span>
  );
}
