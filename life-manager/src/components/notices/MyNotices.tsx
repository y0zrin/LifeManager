/** 設定 → 通知 の「自分への通知」（PC だけ。#588）: 種類・出す場所・窓を出さない時間・× を押した時。選ぶと保存する */
import type { DisplaySettings } from "../../hooks/useDisplaySettings";
import { tr } from "../../lib/i18n";
import { NOTICE_SWITCHES, type NoticeCorner } from "../../lib/notices";
import { Seg, Switch } from "../common/Seg";
import { NoticeCard } from "./NoticeCard";

const CORNERS: { key: NoticeCorner; label: string; title?: string }[] = [
  { key: "top-right", label: tr("↗ 右上") },
  { key: "bottom-right", label: tr("↘ 右下") },
  { key: "top-left", label: tr("↖ 左上") },
  { key: "bottom-left", label: tr("↙ 左下") },
  { key: "off", label: tr("アプリの中だけ"), title: tr("窓の外には出さず、アプリの右上に出します。窓を閉じているあいだの通知は 🔔 のりれきで見られます") },
];
const ON_CLOSE: { key: "tray" | "quit"; label: string; title?: string }[] = [
  { key: "tray", label: tr("インジケーターに残す"), title: tr("画面の右下のインジケーター（タスクトレイ）に残り、通知を出し続けます。終えるときはアイコンを右クリック →「終了する」") },
  { key: "quit", label: tr("終了する"), title: tr("閉じているあいだは通知も出ません") },
];

interface MyNoticesProps {
  settings: DisplaySettings;
  onChange: (patch: Partial<DisplaySettings>) => void;
  onTest?: () => void;
}

export function MyNotices({ settings, onChange, onTest }: MyNoticesProps) {
  const { mutedNotices: muted, quietTime: quiet } = settings;
  return (
    <NoticeCard title={tr("自分への通知")} shared={false} actions={onTest && <button type="button" className="btn-sm" onClick={onTest}>{tr("🔔 ためしに出す")}</button>}>
      <div className="nc-row">
        <b>{tr("種類")}</b>
        <div className="nc-chips">
          {NOTICE_SWITCHES.map((s) => {
            const on = !muted.includes(s.key);
            return (
              <button key={s.key} type="button" className={`nc-chip${on ? " on" : ""}`} aria-pressed={on} onClick={() => onChange({ mutedNotices: on ? [...muted, s.key] : muted.filter((k) => k !== s.key) })}>
                {s.label}
              </button>
            );
          })}
        </div>
      </div>
      <div className="nc-row">
        <b>{tr("出す場所")}</b>
        <Seg label={tr("出す場所")} value={settings.noticeCorner} items={CORNERS} onChange={(noticeCorner) => onChange({ noticeCorner })} />
      </div>
      <div className="nc-row">
        <b title={tr("その間に届いた通知は、🔔 のりれきに残ります")}>{tr("窓を出さない時間")}</b>
        <Switch on={quiet.on} label={tr("窓を出さない時間")} onChange={(on) => onChange({ quietTime: { ...quiet, on } })} />
        {quiet.on && (
          <span className="nc-time">
            <input type="time" value={quiet.from} aria-label={tr("始まる時刻")} onChange={(e) => e.target.value && onChange({ quietTime: { ...quiet, from: e.target.value } })} />
            {tr("〜")}
            <input type="time" value={quiet.to} aria-label={tr("終わる時刻")} onChange={(e) => e.target.value && onChange({ quietTime: { ...quiet, to: e.target.value } })} />
          </span>
        )}
      </div>
      <div className="nc-row">
        <b>{tr("× を押した時")}</b>
        <Seg label={tr("× を押した時")} value={settings.closeToTray ? "tray" : "quit"} items={ON_CLOSE} onChange={(k) => onChange({ closeToTray: k === "tray" })} />
      </div>
    </NoticeCard>
  );
}
