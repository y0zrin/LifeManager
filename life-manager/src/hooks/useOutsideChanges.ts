import { useEffect, useRef } from "react";

/**
 * アプリの外（ターミナルのコマンド）で変わるものを読み直すきっかけ（7-40 #508）: 画面を移ったとき（moved）と、アプリに戻ってきたとき（returned）。
 * GitHub のタスクは useRemoteRefresh が読み直す
 */
export function useOutsideChanges(view: string, reload: (why: "moved" | "returned") => void) {
  const reloadRef = useRef(reload);
  reloadRef.current = reload;

  useEffect(() => reloadRef.current("moved"), [view]);

  useEffect(() => {
    const onFocus = () => reloadRef.current("returned");
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
}
