/** 設定 → 通知 のカードの枠: 見出しと、設定の範囲（この PC だけ・チームで共有。null なら出さない）、右上のボタン */
import type { ReactNode } from "react";
import { tr } from "../../lib/i18n";

export function Scope({ shared }: { shared: boolean }) {
  return <span className="nc-scope">{shared ? tr("👥 チームで共有") : tr("💻 この PC だけ")}</span>;
}

export function NoticeCard({ title, shared, actions, children }: { title: string; shared: boolean | null; actions?: ReactNode; children: ReactNode }) {
  return (
    <div className="form-card nc">
      <div className="nc-head">
        <h3 className="settings-section-title">{title}</h3>
        {shared !== null && <Scope shared={shared} />}
        {actions && <span className="nc-actions">{actions}</span>}
      </div>
      {children}
    </div>
  );
}
