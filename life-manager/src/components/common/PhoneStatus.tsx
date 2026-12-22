import { useEffect, useRef, useState } from "react";
import { CELEBRATE_EVENT, type CelebrateDetail } from "../../lib/celebrate";
import { isLoadError, phoneNotice, repeatsDone } from "../../lib/statusLine";
import { tr } from "../../lib/i18n";

/** 終わった操作の結果を出しておく長さ */
const DONE_MS = 4000;
/** 完了の知らせ（Celebration）が出たとき、同じ操作の結果をこのあいだは出さない */
const SAME_OP_MS = 800;

interface PhoneStatusProps {
  /** 知らせの文と、出すたびに増える番号（同じ文が続けて出ても、もう一度出すため） */
  status: string;
  no: number;
}

/**
 * スマホ: 操作の結果とエラーを、画面の下（メモのボタンの上）に出す（7-33）。PC では上のバーに出るが、スマホには上のバーがない。
 * 結果は少しで消え、エラーは × を押すか、ほかの画面へ移るまで残る
 */
export function PhoneStatus({ status, no }: PhoneStatusProps) {
  const [shown, setShown] = useState<{ text: string; kind: "done" | "error" } | null>(null);
  const quietUntil = useRef(0);
  // 完了の知らせを出したタスク（「#57」）。続けて完了にすると、結果の文は、次のタスクの知らせのあとに来る
  const celebrated = useRef(new Set<string>());
  const last = useRef("");

  useEffect(() => {
    const repeated = last.current === status;
    last.current = status;
    // 一覧を読めないあいだは、読み直すたびに同じエラーが来る。閉じたあとに、同じ文をまた出さない
    if (repeated && isLoadError(status)) return;
    const kind = phoneNotice(status);
    const said = [...celebrated.current].find((label) => repeatsDone(status, label));
    if (said) celebrated.current.delete(said);
    if (!kind || said || (kind === "done" && Date.now() < quietUntil.current)) {
      setShown(null);
      return;
    }
    setShown({ text: status, kind });
    if (kind === "error") return;
    const id = window.setTimeout(() => setShown(null), DONE_MS);
    return () => window.clearTimeout(id);
  }, [status, no]);

  // タスクを完了にしたときは、完了の知らせが出るので、結果の文は重ねない
  useEffect(() => {
    function onDone(e: Event) {
      const detail = (e as CustomEvent<CelebrateDetail>).detail;
      if (detail.kind !== "done") return;
      celebrated.current.add(detail.label);
      quietUntil.current = Date.now() + SAME_OP_MS;
      setShown((prev) => (prev?.kind === "done" ? null : prev));
    }
    window.addEventListener(CELEBRATE_EVENT, onDone);
    return () => window.removeEventListener(CELEBRATE_EVENT, onDone);
  }, []);

  if (!shown) return null;
  return (
    <div key={no} className={`git-notice git-notice--${shown.kind} phone-status`} role={shown.kind === "error" ? "alert" : "status"}>
      <div className="git-notice-text">{shown.text}</div>
      <button type="button" className="git-notice-close" aria-label={tr("閉じる")} onClick={() => setShown(null)}>
        ×
      </button>
    </div>
  );
}
