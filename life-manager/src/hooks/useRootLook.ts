import { useEffect, useState } from "react";

const REDUCE = "(prefers-reduced-motion: reduce)";

function read(): { theme: string; still: boolean } {
  const root = document.documentElement;
  return {
    theme: root.dataset.theme ?? "chalk",
    still: root.classList.contains("stage-still") || window.matchMedia(REDUCE).matches,
  };
}

/**
 * 画面全体に当たっているテーマと、背景の動きを止めているか。
 * はじめに見た目を選ぶ画面は、設定を変えずに html の data-theme だけを変えるので、html の属性を見る
 */
export function useRootLook() {
  const [look, setLook] = useState(read);
  useEffect(() => {
    const check = () => {
      const next = read();
      setLook((prev) => (prev.theme === next.theme && prev.still === next.still ? prev : next));
    };
    const seen = new MutationObserver(check);
    seen.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class"] });
    const mq = window.matchMedia(REDUCE);
    mq.addEventListener("change", check);
    check();
    return () => {
      seen.disconnect();
      mq.removeEventListener("change", check);
    };
  }, []);
  return look;
}
