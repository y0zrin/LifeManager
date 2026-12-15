// 設定 → 接続 の「このプロジェクト（この PC だけ）」（L-10・4-7 #161）。
// ローカルのプロジェクトのフォルダ・記録・使う人を出す（今の状態だけ。説明は見出しの title。変更 17）
import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { localInfo, type LocalInfo } from "../../lib/project";
import { isMobile } from "../../lib/platform";
import { localeTag, tr } from "../../lib/i18n";

function when(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString(localeTag(), { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function LocalProjectCard({ name }: { name: string }) {
  const [info, setInfo] = useState<LocalInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    localInfo(name)
      .then((i) => {
        if (!alive) return;
        setInfo(i);
        setError(null);
      })
      .catch((e) => alive && setError(String(e)));
    return () => {
      alive = false;
    };
  }, [name]);

  return (
    <div className="form-card" id="settings-local">
      <h3 className="settings-section-title" style={{ marginBottom: "var(--space-sm)" }}
        title={tr("タスク・コメント・日誌は、作品のフォルダの .lifemanager に置き、変えるたびに git で記録します（作品の git には入りません）")}>
        {tr("このプロジェクト（この PC だけ）")}
      </h3>
      {error && <p className="local-folder-message local-folder-message--error">{error}</p>}
      {info && (
        <dl className="setup-summary">
          <dt>{tr("作品のフォルダ")}</dt>
          <dd>
            {info.root}
            {!isMobile && (
              <>
                {" "}
                <button type="button" className="btn-sm" onClick={() => revealItemInDir(info.root).catch((e) => setError(String(e)))}>
                  {tr("🗂 エクスプローラーで表示")}
                </button>
              </>
            )}
          </dd>
          <dt>{tr("データのフォルダ")}</dt>
          <dd>{info.data}</dd>
          <dt>{tr("記録")}</dt>
          <dd>
            {!info.recording
              ? tr("git が見つからないので、記録していません。git を入れると、次の変更から記録します")
              : info.last_at
                ? `${when(info.last_at)}　${info.last_title ?? ""}`
                : tr("まだ記録はありません")}
          </dd>
          <dt>{tr("使う人")}</dt>
          <dd>{info.person}</dd>
        </dl>
      )}
    </div>
  );
}
