/** 設定 → 通知 の「Discord」（#588）: つなぎ先の状態と、送るイベント */
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { tr, translateMessage } from "../../lib/i18n";
import { invoke } from "../../lib/invoke";
import { dayHead, hhmm } from "../../lib/notices";
import type { EventConfigRead } from "../../lib/noticeLevels";
import type { EventNotificationConfig } from "../../lib/types";
import { EventLevels } from "./EventLevels";
import { NoticeCard } from "./NoticeCard";

/** 送れなかった理由と数（Rust の notify::discord::state） */
interface DiscordState {
  /** gone = Webhook が削除されている */
  kind: string | null;
  message: string | null;
  at: string | null;
  unsent: number;
}

interface DiscordCardProps {
  owner: string;
  repo: string;
  local: boolean;
  config: EventNotificationConfig | null;
  configRead: EventConfigRead;
  onSaveConfig: (config: EventNotificationConfig) => Promise<void>;
  /** 空なら解除 */
  onSetWebhook: (url: string) => Promise<void>;
  onLoadWebhook: () => Promise<string>;
  onTestWebhook: (url: string) => Promise<void>;
}

export function DiscordCard({ owner, repo, local, config, configRead, onSaveConfig, onSetWebhook, onLoadWebhook, onTestWebhook }: DiscordCardProps) {
  // null = まだ読んでいない
  const [url, setUrl] = useState<string | null>(null);
  const [input, setInput] = useState<string | null>(null);
  const [busy, setBusy] = useState<"save" | "test" | "resend" | null>(null);
  const [failed, setFailed] = useState<DiscordState | null>(null);

  const readState = useCallback(async () => {
    try {
      const s = JSON.parse(await invoke<string>("discord_state", { owner, repo })) as DiscordState;
      setFailed(s.kind || s.unsent > 0 ? s : null);
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  useEffect(() => {
    let live = true;
    onLoadWebhook().then((u) => live && setUrl(u || ""));
    void readState();
    const off = listen("discord-failed", () => void readState());
    return () => {
      live = false;
      off.then((stop) => stop()).catch(() => {});
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readState]);

  /** 失敗は、上のバーに出る（useRepoSettings） */
  async function run(what: "save" | "test" | "resend", work: () => Promise<unknown>) {
    setBusy(what);
    try {
      await work();
    } catch {
      // 表示済み
    } finally {
      setBusy(null);
      void readState();
    }
  }

  const save = (next: string) =>
    run("save", async () => {
      await onSetWebhook(next);
      setUrl(next);
      setInput(null);
    });

  const form = (
    <form
      className="dc-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (input?.trim()) void save(input.trim());
      }}
    >
      <input type="text" className="input-full" value={input ?? ""} placeholder="https://discord.com/api/webhooks/..." aria-label={tr("Webhook の URL")} autoFocus={input !== null} onChange={(e) => setInput(e.target.value)} />
      <button type="submit" className="btn-primary" disabled={!input?.trim() || busy !== null}>{tr("登録")}</button>
      {url && <button type="button" className="btn-sm" onClick={() => setInput(null)}>{tr("やめる")}</button>}
      <details className="dc-how">
        <summary>{tr("Webhook URLの取得方法")}</summary>
        <ol>
          <li>{tr("Discordでサーバーの「サーバー設定」を開く")}</li>
          <li>{tr("「連携サービス」→「ウェブフック」を選択")}</li>
          <li>{tr("「新しいウェブフック」を作成し、通知先チャンネルを選択")}</li>
          <li>{tr("「ウェブフックURLをコピー」してここに貼り付け")}</li>
        </ol>
      </details>
    </form>
  );

  return (
    <NoticeCard title="Discord" shared={!local}>
      {url !== null && (url === "" || input !== null) && form}
      {url && input === null && (
        <div className={`dc-now${failed ? " ng" : ""}`}>
          <span className="dc-icon" aria-hidden="true">🎮</span>
          <div className="dc-text">
            {failed ? (
              <>
                <b>{failed.at ? tr("⚠️ {at} の通知を送れませんでした", { at: `${dayHead(failed.at).date} ${hhmm(failed.at)}` }) : tr("⚠️ 送れなかった通知が {n} 件あります", { n: failed.unsent })}</b>
                {failed.message && <small>{failed.kind === "gone" ? tr("Webhook が見つかりません。Discord で削除された可能性があります") : translateMessage(failed.message)}</small>}
              </>
            ) : (
              <>
                <b>{tr("つながっています")} <span className="dc-ok" aria-hidden="true">✓</span></b>
                <small>{tr("Webhook の URL は、この PC に保存しています")}</small>
              </>
            )}
          </div>
          <span className="dc-buttons">
            {failed && failed.unsent > 0 && failed.kind !== "gone" && (
              <button type="button" className="btn-primary" disabled={busy !== null} onClick={() => run("resend", async () => { await invoke("discord_resend", { owner, repo }); setFailed(null); })}>{tr("もう一度送る")}</button>
            )}
            <button type="button" className={failed?.kind === "gone" ? "btn-primary" : "btn-sm"} disabled={busy !== null} onClick={() => setInput("")}>{tr("つなぎ直す")}</button>
            <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => run("test", () => onTestWebhook(url))}>{busy === "test" ? tr("送信中...") : tr("テスト送信")}</button>
            <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => save("")}>{tr("解除")}</button>
          </span>
        </div>
      )}
      {url && <EventLevels config={config} read={configRead} local={local} onSave={onSaveConfig} />}
    </NoticeCard>
  );
}
