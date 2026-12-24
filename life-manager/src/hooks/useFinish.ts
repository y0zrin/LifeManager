// カードの「完了」: キラキラとスタンプ（重ねの側）→ しぼんで消える → 閉じる（動きを使わないときは、すぐ閉じる）。
// 「元に戻す」（#232）と、閉じられなかった時にカードを元の所へ戻すところ（7-34）まで。IssueCard と、スマホの PhoneCard で使う
import { useRef, useState, type RefObject } from "react";
import { celebrateDone } from "../lib/celebrate";
import { motionOn } from "../lib/motion";
import type { WriteFailure } from "../lib/types";

export type Leaving = "none" | "stamp" | "shrink";

export function useFinish(
  number: number,
  cardRef: RefObject<HTMLElement | null>,
  onClose: (n: number) => Promise<WriteFailure>,
  onReopen: (n: number, undo?: boolean) => Promise<WriteFailure>,
) {
  const [leaving, setLeaving] = useState<Leaving>("none");
  // 「元に戻す」: まだ閉じていなければ止める。閉じたあとなら、閉じ終わるのを待ってから開き直す
  const closeTimers = useRef<number[]>([]);
  const closing = useRef<Promise<WriteFailure> | null>(null);

  function finish(button: Element | null) {
    if (leaving !== "none") return;
    const comeBack = () => {
      if (cardRef.current) cardRef.current.style.height = "";
      setLeaving("none");
    };
    const close = () => {
      const work = onClose(number);
      closing.current = work;
      // 閉じられなかったら、お祝いを消して、カードを元の所へ戻す（7-34）
      void work.then((why) => {
        if (why === null) return;
        cancel();
        comeBack();
      });
    };
    const undo = () => {
      closeTimers.current.forEach((t) => window.clearTimeout(t));
      closeTimers.current = [];
      comeBack();
      const done = closing.current;
      closing.current = null;
      if (done) void done.then((why) => (why === null ? onReopen(number, true) : why));
    };
    const cancel = celebrateDone(`#${number}`, button, undefined, undo);
    if (!motionOn()) {
      close();
      return;
    }
    setLeaving("stamp");
    closeTimers.current = [
      window.setTimeout(() => {
        const el = cardRef.current;
        if (el) el.style.height = `${el.offsetHeight}px`;
        requestAnimationFrame(() => setLeaving("shrink"));
      }, 600),
      // 画面を移っても閉じるように、ここで呼ぶ
      window.setTimeout(close, 950),
    ];
  }

  return { leaving, finish };
}
