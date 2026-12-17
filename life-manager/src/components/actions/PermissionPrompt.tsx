import { useEffect, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { authInstallUrl, TOKENS_PAGE } from "../../lib/auth";
import { hasPermission, installationPermissions, type InstallationInfo, type NeededPermission } from "../../lib/actions";
import { tr, trx } from "../../lib/i18n";
import { copyText } from "../../lib/clipboard";

// 同じアカウントの権限は、開き直すまで覚えておく（画面ごとに読み直さない）
const cache = new Map<string, InstallationInfo>();

interface PermissionPromptProps {
  owner: string;
  currentUser: string;
  need: NeededPermission[];
  /** GitHub が断ったときの説明（そのまま小さく出す） */
  message?: string | null;
  onRetry?: () => void;
  /** 小さく（Actions の山の中の、セキュリティの行など） */
  compact?: boolean;
}

/** 権限が足りないときに、どこで何をすればよいかを促す（承認の画面を開く・リーダーに送る文をコピー・トークンの画面を開く） */
export function PermissionPrompt({ owner, currentUser, need, message, onRetry, compact }: PermissionPromptProps) {
  const [info, setInfo] = useState<InstallationInfo | null>(cache.get(owner) ?? null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let alive = true;
    installationPermissions(owner)
      .then((i) => {
        cache.set(owner, i);
        if (alive) setInfo(i);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [owner]);

  const names = need.map((p) => `${p.name}（${p.access === "write" ? "Read and write" : "Read-only"}）`).join(tr("・"));
  const missing = info?.kind === "app" && info.installed ? need.filter((p) => !hasPermission(info.permissions, p)) : [];
  const mine = owner.toLowerCase() === currentUser.toLowerCase();
  const leaderText = tr("Life Manager で使えるように、権限の更新（{join}）を承認してください。GitHub の Settings → Applications → Installed GitHub Apps → Life Manager App（Configure）で承認できます。", { join: need.map((p) => p.name).join(tr("・")) });

  async function copy() {
    try {
      await copyText(leaderText);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      // 写せなくても、文は画面に出ている
    }
  }

  let body: ReactNode;
  if (!info) {
    body = <p className="muted">{tr("Life Manager の権限を確かめています…")}</p>;
  } else if (info.kind === "token") {
    body = (
      <>
        <p>
          {trx("今のトークン（自分で作ったトークン）に、<0>{names}</0> の権限を足します。GitHub のトークンの画面で、このトークンを選んで Edit → Repository permissions。", { names }, [<b />])}
        </p>
        <div className="ac-setup-actions">
          <button type="button" className="btn-sm primary" onClick={() => openUrl(TOKENS_PAGE).catch(() => {})}>
            {tr("トークンの画面を開く ↗")}
          </button>
        </div>
      </>
    );
  } else if (!info.installed) {
    body = (
      <>
        <p>
          {trx("<0>{owner}</0> に Life Manager が入っていません。", { owner }, [<b />])}{mine ? tr("入れて、このリポジトリを選ぶと使えます。") : tr("持ち主（{owner}）が入れると使えます。", { owner })}
        </p>
        {mine && (
          <div className="ac-setup-actions">
            <button type="button" className="btn-sm primary" onClick={() => authInstallUrl().then((u) => openUrl(u)).catch(() => {})}>
              {tr("Life Manager を入れる画面を開く ↗")}
            </button>
          </div>
        )}
      </>
    );
  } else if (missing.length > 0) {
    body = (
      <>
        <p>
          {tr("まだ承認されていない権限:")}{" "} <b>{missing.map((p) => p.name).join(tr("・"))}</b>。
          {mine ? tr("開いた画面の上の「Review request」（権限の更新）から承認します。") : tr("持ち主（{owner}）が GitHub で承認します。", { owner })}
        </p>
        <div className="ac-setup-actions">
          {mine && info.html_url && (
            <button type="button" className="btn-sm primary" onClick={() => openUrl(info.html_url!).catch(() => {})}>
              {tr("GitHub で承認する ↗")}
            </button>
          )}
          {!mine && (
            <button type="button" className="btn-sm primary" onClick={copy}>
              {copied ? tr("✔ コピーしました") : tr("持ち主に送る文をコピー")}
            </button>
          )}
        </div>
        <p className="muted">{tr("承認の知らせが届いていないときは、Life Manager の作り手が権限を足したあとに届きます。")}</p>
      </>
    );
  } else {
    body = (
      <>
        <p>{tr("権限はそろっています。このリポジトリが、Life Manager を使うリポジトリに選ばれていないかもしれません。")}</p>
        {info.html_url && (
          <div className="ac-setup-actions">
            <button type="button" className="btn-sm primary" onClick={() => openUrl(info.html_url!).catch(() => {})}>
              {tr("使うリポジトリを選ぶ画面を開く ↗")}
            </button>
          </div>
        )}
      </>
    );
  }

  return (
    <div className={`ac-setup${compact ? " compact" : ""}`}>
      {!compact && <b className="ac-setup-title">{tr("🔑 Life Manager の権限を足すと使えます")}</b>}
      {body}
      {message && !compact && <p className="ac-setup-message">{message}</p>}
      {onRetry && (
        <div className="ac-setup-actions">
          <button type="button" className="btn-sm" onClick={onRetry}>
            {tr("承認したのでもう一度読み込む")}
          </button>
        </div>
      )}
    </div>
  );
}
