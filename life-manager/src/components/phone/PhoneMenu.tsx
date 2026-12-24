// スマホのメニュー（ホーム）: 上に数（見るだけ）、中に「あなたがすること」、下に画面の札（ドックにない画面と、メモ・リポジトリの切り替え）
import type { ReactNode } from "react";
import { PhoneBar } from "./PhoneBar";
import { tr } from "../../lib/i18n";

export interface PhoneTile {
  key: string;
  icon: string;
  label: string;
  badge?: number;
  onOpen: () => void;
}

interface PhoneMenuProps {
  /** チームの仕事（ローカルのプロジェクトでは出さない） */
  team: ReactNode;
  nums: ReactNode;
  /** あなたがすること（同じく、ローカルでは出さない）と、その数 */
  todos: ReactNode;
  todoCount: number;
  tiles: PhoneTile[];
}

export function PhoneMenu({ team, nums, todos, todoCount, tiles }: PhoneMenuProps) {
  return (
    <div className="content phone-page">
      {team}
      <div className="ph-panel">{nums}</div>
      {todos && (
        <section className="ph-panel">
          <h2 className="ph-title">
            {tr("✅ あなたがすること")} {todoCount > 0 && <span className="phone-n red">{todoCount}</span>}
          </h2>
          {todos}
        </section>
      )}
      <PhoneBar>
        <nav className="phone-tiles" aria-label={tr("画面")}>
          {tiles.map((t) => (
            <button key={t.key} type="button" className="phone-tile" onClick={t.onOpen}>
              {t.badge ? <span className="phone-n red">{t.badge}</span> : null}
              <span className="phone-tile-icon" aria-hidden="true">{t.icon}</span>
              <span className="phone-tile-label">{t.label}</span>
            </button>
          ))}
        </nav>
      </PhoneBar>
    </div>
  );
}
