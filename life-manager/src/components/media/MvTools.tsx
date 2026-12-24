// ファイルを見る画面の、見せ方のボタン（倍率・折り返す・ワイヤーなど）。PC は中身の上に重ねて、スマホは画面の下の段に出す
import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { usePhone } from "../../hooks/usePhone";

/** スマホで、ボタンを出す所（MediaViewer の下の段） */
export const MvToolsSlot = createContext<HTMLElement | null>(null);

export function MvTools({ right, children }: { right?: boolean; children: ReactNode }) {
  const phone = usePhone();
  const slot = useContext(MvToolsSlot);
  if (!phone) return <div className={`mv-toolbar${right ? " right" : ""}`}>{children}</div>;
  return slot && createPortal(children, slot);
}
