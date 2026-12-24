// スマホの、画面の下にある操作（1.1.1）。上 = 見るだけ・中 = メイン・下 = 操作 で並べるので、
// 各画面の検索・切り替え・追加などは、ドックのすぐ上の段（PhoneBar）に置く
import { createContext, useContext, useLayoutEffect, useRef, type ButtonHTMLAttributes, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import type { MemoButtonPosition } from "../../hooks/useDisplaySettings";
import { openMemo } from "../../lib/memo";
import { tr } from "../../lib/i18n";

/** ドックのすぐ上の、段を出す所（PhoneFoot が作る） */
export const PhoneSlotContext = createContext<HTMLElement | null>(null);
/** メモのボタンを段のどちらの端に置くか（設定 → 表示 の「メモのボタン」） */
export const PhoneMemoContext = createContext<MemoButtonPosition>("bottom-right");

/** 枠の高さを測って、html の変数（name）に入れる */
export function useHeightVar(ref: RefObject<HTMLElement | null>, name: string) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const root = document.documentElement;
    const put = () => root.style.setProperty(name, `${el.offsetHeight}px`);
    put();
    const seen = new ResizeObserver(put);
    seen.observe(el);
    return () => {
      seen.disconnect();
      root.style.removeProperty(name);
    };
  }, [ref, name]);
}

/**
 * 画面のいちばん下の枠。段とドックを縦に並べて、高さを --phone-bottom に入れる。
 * 本文の下の余白・知らせ・机・ガントの高さは、全部この値で決まる
 */
export function PhoneFoot({ slotRef, notice, children }: { slotRef: (el: HTMLElement | null) => void; notice?: ReactNode; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useHeightVar(ref, "--phone-bottom");
  return (
    <div className="phone-foot" ref={ref}>
      {notice}
      <div className="phone-slot" ref={slotRef} />
      {children}
    </div>
  );
}

/** 操作の段（PhoneRow を 1〜2 段）を、ドックのすぐ上に出す */
export function PhoneBar({ children }: { children: ReactNode }) {
  const slot = useContext(PhoneSlotContext);
  return slot ? createPortal(<div className="phone-bar">{children}</div>, slot) : null;
}

/** 段。memo を付けると、端にメモのボタンを置く */
export function PhoneRow({ memo, children }: { memo?: boolean; children: ReactNode }) {
  const at = useContext(PhoneMemoContext);
  return (
    <div className="phone-row">
      {memo && at !== "hidden" && (
        <button type="button" className={`phone-btn phone-btn--icon phone-memo${at.endsWith("right") ? " at-right" : ""}`} aria-label={tr("メモを投入{keyHint}", { keyHint: "" })} onClick={openMemo}>
          <span aria-hidden="true">📝</span>
        </button>
      )}
      {children}
    </div>
  );
}

interface PhoneBtnProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** icon = 48px の四角（絵だけ。aria-label を付ける）、wide = 残りの幅いっぱい、なし = 字の幅 */
  size?: "icon" | "wide";
  /** かかっている・開いている（絞り込みをかけている時など） */
  on?: boolean;
}

export function PhoneBtn({ size, on, className = "", children, ...rest }: PhoneBtnProps) {
  return (
    <button type="button" {...rest} className={`phone-btn${size ? ` phone-btn--${size}` : ""}${on ? " on" : ""} ${className}`.trimEnd()}>
      {children}
    </button>
  );
}

/** 段の中の切り替え（自分/全員、本文/履歴 など）。fit を付けると、残りの幅まで広げず、字の幅だけにする */
export function PhoneSeg<K extends string>({ label, value, items, onChange, fit }: { label: string; value: K | null; items: { key: K; label: ReactNode; name?: string }[]; onChange: (key: K) => void; fit?: boolean }) {
  return (
    <div className={`phone-seg${fit ? " phone-seg--fit" : ""}`} role="group" aria-label={label}>
      {items.map((it) => (
        <button key={it.key} type="button" className={value === it.key ? "on" : undefined} aria-pressed={value === it.key} aria-label={it.name} onClick={() => onChange(it.key)}>
          {it.label}
        </button>
      ))}
    </div>
  );
}

/** 絞り込みの絵（じょうご） */
export function FilterIcon() {
  return (
    <svg className="phone-svg" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M3 5h18l-7 8.5V20l-4-2v-4.5z" fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
    </svg>
  );
}
