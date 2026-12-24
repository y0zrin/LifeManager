// スマホで長い文を書いている間の段。キーボードのすぐ上に出て、下の段とドックは隠す
import { useLayoutEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** これより縮んだら、キーボードが出ているとみなす */
const KEYBOARD_MIN = 100;

/** 書いている間だけ置く。端末の「戻る」などでキーボードが閉じたら、欄から離れる（書くのをやめたことになる） */
export function PhoneWriteBar({ children }: { children: ReactNode }) {
  useLayoutEffect(() => {
    const root = document.documentElement;
    const vv = window.visualViewport;
    const full = window.innerHeight;
    let up = false;
    const onResize = () => {
      if (!vv) return;
      const open = full - vv.height > KEYBOARD_MIN;
      if (!open && up) (document.activeElement as HTMLElement | null)?.blur();
      up = open;
    };
    root.classList.add("phone-writing");
    vv?.addEventListener("resize", onResize);
    return () => {
      root.classList.remove("phone-writing");
      vv?.removeEventListener("resize", onResize);
    };
  }, []);
  return createPortal(<div className="phone-bar phone-write">{children}</div>, document.body);
}
