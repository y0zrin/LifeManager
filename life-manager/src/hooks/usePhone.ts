// スマホの画面（1.1.1）を出すか。スマホ版で、幅が 639px 以下の時だけ true。
// 折りたたみを開いた時（640px 以上）と、PC の窓を細くした時は、今までの画面のまま
import { useEffect, useLayoutEffect, useSyncExternalStore } from "react";
import { isMobile } from "../lib/platform";

const narrow = isMobile && typeof window !== "undefined" ? window.matchMedia("(max-width: 639px)") : null;

function subscribe(changed: () => void): () => void {
  narrow?.addEventListener("change", changed);
  return () => narrow?.removeEventListener("change", changed);
}

const read = () => narrow?.matches ?? false;

export function usePhone(): boolean {
  return useSyncExternalStore(subscribe, read);
}

/**
 * html に phone のクラスを付ける（phone.css は、全部このクラスの下に書く。下から出るパネルは body に出すので、アプリの枠では絞れない）。
 * --kb は、画面の下にかぶっているキーボードの高さ（キーボードの分だけ画面が縮む端末では 0）。App で 1 回だけ使う
 */
export function usePhoneRoot(): boolean {
  const phone = usePhone();
  useLayoutEffect(() => {
    document.documentElement.classList.toggle("phone", phone);
    return () => document.documentElement.classList.remove("phone");
  }, [phone]);
  useEffect(() => {
    const vv = window.visualViewport;
    if (!phone || !vv) return;
    const root = document.documentElement;
    const put = () => root.style.setProperty("--kb", `${Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop))}px`);
    put();
    vv.addEventListener("resize", put);
    vv.addEventListener("scroll", put);
    return () => {
      vv.removeEventListener("resize", put);
      vv.removeEventListener("scroll", put);
      root.style.removeProperty("--kb");
    };
  }, [phone]);
  return phone;
}
