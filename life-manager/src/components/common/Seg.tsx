/** 並べた選択肢から 1 つを選ぶボタンと、オン・オフのスイッチ */
import type { ReactNode } from "react";

interface SegProps<K extends string> {
  /** 何を選ぶか（読み上げに使う） */
  label: string;
  value: K;
  items: { key: K; label: ReactNode; title?: string }[];
  onChange: (key: K) => void;
}

export function Seg<K extends string>({ label, value, items, onChange }: SegProps<K>) {
  return (
    <div className="seg-row" role="group" aria-label={label}>
      {items.map((it) => (
        <button key={it.key} type="button" className={value === it.key ? "on" : undefined} aria-pressed={value === it.key} title={it.title} onClick={() => onChange(it.key)}>
          {it.label}
        </button>
      ))}
    </div>
  );
}

export function Switch({ on, label, onChange, disabled }: { on: boolean; label: string; onChange: (on: boolean) => void; disabled?: boolean }) {
  return <button type="button" className={`sw${on ? " on" : ""}`} role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)} />;
}
