import { useCallback, useEffect, useRef, useState } from "react";
import { CELEBRATE_EVENT, type CelebrateDetail } from "../../lib/celebrate";
import { isLoadError, phoneNotice, repeatsDone } from "../../lib/statusLine";
import { SNACK_EVENT, type SnackDetail } from "../../lib/snack";
import { tr } from "../../lib/i18n";
import { usePhone } from "../../hooks/usePhone";

/** 終わった操作の結果を出しておく長さ */
const DONE_MS = 4000;
/** 「元に戻す」がある知らせを出しておく長さ（完了の知らせと同じ） */
const UNDO_MS = 6000;
/** 完了の知らせ（Celebration）が出たとき、同じ操作の結果をこのあいだは出さない */
const SAME_OP_MS = 800;

interface PhoneStatusProps {
  /** 知らせの文と、出すたびに増える番号（同じ文が続けて出ても、もう一度出すため） */
  status: string;
  no: number;
}

interface Shown {
  text: string;
  kind: "done" | "error";
  undo?: () => void;
  key: number;
}

/**
 * スマホ: 操作の結果とエラーを、画面の下（メモのボタンの上）に出す（7-33）。PC では上のバーに出るが、スマホには上のバーがない。
 * 結果は少しで消え、エラーは × を押すか、ほかの画面へ移るまで残る。状態を変えた時などは「元に戻す」も出す（1.1.1）
 */
export function PhoneStatus({ status, no }: PhoneStatusProps) {
  const phone = usePhone();
  const [shown, setShown] = useState<Shown | null>(null);
  const timer = useRef(0);
  const seq = useRef(0);
  const quietUntil = useRef(0);
  // 完了の知らせを出したタスク（「#57」）。続けて完了にすると、結果の文は、次のタスクの知らせのあとに来る
  const celebrated = useRef(new Set<string>());
  const last = useRef("");
  // 「元に戻す」を出している間に来る、同じことを言うだけの結果の文の頭
  const same = useRef<string | null>(null);

  const put = useCallback((next: Omit<Shown, "key"> | null, ms = 0) => {
    window.clearTimeout(timer.current);
    if (!next?.undo) same.current = null;
    setShown(next && { ...next, key: ++seq.current });
    if (next && ms) {
      timer.current = window.setTimeout(() => {
        same.current = null;
        setShown(null);
      }, ms);
    }
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  useEffect(() => {
    const repeated = last.current === status;
    last.current = status;
    // 一覧を読めないあいだは、読み直すたびに同じエラーが来る。閉じたあとに、同じ文をまた出さない
    if (repeated && isLoadError(status)) return;
    const kind = phoneNotice(status);
    const said = [...celebrated.current].find((label) => repeatsDone(status, label, phone));
    if (said) celebrated.current.delete(said);
    // 「元に戻す」は、同じことを言う文や、読み直しの途中の文では消さない
    if (same.current !== null && (!kind || (kind === "done" && status.startsWith(same.current)))) return;
    if (!kind || said || (kind === "done" && Date.now() < quietUntil.current)) {
      put(null);
      return;
    }
    put({ text: status, kind }, kind === "error" ? 0 : DONE_MS);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status, no, put]);

  // タスクを完了にしたときは、完了の知らせが出るので、結果の文は重ねない
  useEffect(() => {
    function onDone(e: Event) {
      const detail = (e as CustomEvent<CelebrateDetail>).detail;
      if (detail.kind !== "done") return;
      celebrated.current.add(detail.label);
      quietUntil.current = Date.now() + SAME_OP_MS;
      same.current = null;
      setShown((prev) => (prev?.kind === "done" ? null : prev));
    }
    function onSnack(e: Event) {
      const { text, error, undo, same: head } = (e as CustomEvent<SnackDetail>).detail;
      put({ text, kind: error ? "error" : "done", undo }, error ? 0 : undo ? UNDO_MS : DONE_MS);
      if (undo) same.current = head ?? null;
    }
    window.addEventListener(CELEBRATE_EVENT, onDone);
    window.addEventListener(SNACK_EVENT, onSnack);
    return () => {
      window.removeEventListener(CELEBRATE_EVENT, onDone);
      window.removeEventListener(SNACK_EVENT, onSnack);
    };
  }, [put]);

  if (!shown) return null;
  const { undo } = shown;
  return (
    <div key={shown.key} className={`git-notice git-notice--${shown.kind} phone-status`} role={shown.kind === "error" ? "alert" : "status"}>
      <div className="git-notice-text">{shown.text}</div>
      {undo ? (
        <button type="button" className="phone-status-undo" onClick={() => { put(null); undo(); }}>
          {tr("元に戻す")}
        </button>
      ) : (
        <button type="button" className="git-notice-close" aria-label={tr("閉じる")} onClick={() => put(null)}>
          ×
        </button>
      )}
    </div>
  );
}
