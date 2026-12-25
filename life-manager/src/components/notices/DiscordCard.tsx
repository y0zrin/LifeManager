/** 設定 → 通知 の「Discord」（#588・#271）: つなぎ先（Webhook）の登録と共有、送るイベント */
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { copyText } from "../../lib/clipboard";
import { discordIdOf, type DiscordIds } from "../../lib/discordIds";
import { tr, translateMessage } from "../../lib/i18n";
import { invoke } from "../../lib/invoke";
import { nick } from "../../lib/nickname";
import { dayHead, hhmm } from "../../lib/notices";
import type { EventConfigRead } from "../../lib/noticeLevels";
import type { EventNotificationConfig } from "../../lib/types";
import { MoreMenu, type MoreItem } from "../common/MoreMenu";
import { Switch } from "../common/Seg";
import { EventLevels } from "./EventLevels";
import { NoticeCard, Scope } from "./NoticeCard";

/** 送れなかった理由と数（Rust の notify::discord::state） */
interface DiscordState {
  /** gone = Webhook が削除されている */
  kind: string | null;
  message: string | null;
  at: string | null;
  unsent: number;
}

/** 今のつなぎ先（Rust の notify::share::connection）。URL は画面に渡さない */
interface Connection {
  /** own = この端末だけ、shared = チームで共有 */
  source: "none" | "own" | "shared";
  /** 共有した人のログイン名 */
  by: string | null;
  /** Webhook の名前（Discord に聞けなかった時は null） */
  name: string | null;
  /** 送り先のチャンネルのアドレス */
  link: string | null;
  /** Webhook が削除されている */
  gone: boolean;
  /** null = 確認できなかった */
  private: boolean | null;
  can_write: boolean;
  can_share: boolean;
  /** 公開のリポジトリに、前に共有した URL が残っている */
  exposed: boolean;
}

interface DiscordCardProps {
  owner: string;
  repo: string;
  local: boolean;
  config: EventNotificationConfig | null;
  configRead: EventConfigRead;
  onSaveConfig: (config: EventNotificationConfig) => Promise<void>;
  /** 操作の結果を上のバーに出す */
  onStatus: (message: string) => void;
  members: { login: string }[];
  discordIds: DiscordIds;
  me: string;
  /** 自分の Discord のユーザー ID を登録する画面へ */
  onRegister: () => void;
}

/** 前に読んだつなぎ先。開き直した時は、これを出してから読み直す */
const known = new Map<string, Connection>();

export function DiscordCard({ owner, repo, local, config, configRead, onSaveConfig, onStatus, members, discordIds, me, onRegister }: DiscordCardProps) {
  const place = `${owner}/${repo}`;
  const [conn, setConn] = useState<Connection | null>(known.get(place) ?? null);
  const [readError, setReadError] = useState("");
  /** つなぎ直している・解除してよいか聞いている */
  const [mode, setMode] = useState<"form" | "ask" | null>(null);
  const [input, setInput] = useState("");
  const [share, setShare] = useState(true);
  const [how, setHow] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [failed, setFailed] = useState<DiscordState | null>(null);
  const live = useRef(true);

  const readState = useCallback(async () => {
    try {
      const s = JSON.parse(await invoke<string>("discord_state", { owner, repo })) as DiscordState;
      if (live.current) setFailed(s.kind || s.unsent > 0 ? s : null);
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const readConnection = useCallback(async () => {
    try {
      const next = JSON.parse(await invoke<string>("discord_connection", { owner, repo })) as Connection;
      known.set(place, next);
      if (live.current) setConn(next);
    } catch (e) {
      if (live.current) setReadError(String(e));
    }
  }, [owner, repo, place]);

  useEffect(() => {
    live.current = true;
    void readConnection();
    void readState();
    const off = listen("discord-failed", () => void readState());
    return () => {
      live.current = false;
      off.then((stop) => stop()).catch(() => {});
    };
  }, [readConnection, readState]);

  /** 操作を行って、結果を上のバーに出し、つなぎ先を読み直す */
  async function run(command: string, args: Record<string, unknown> = {}) {
    setBusy(command);
    let ok = true;
    try {
      const result = await invoke<string | number>(command, { owner, repo, ...args });
      if (typeof result === "string") onStatus(result);
    } catch (e) {
      ok = false;
      onStatus(tr("エラー: ") + e);
    }
    // 保存はできて、テストの通知だけが送れないこともあるので、失敗した時も読み直す
    await Promise.all([readConnection(), readState()]);
    if (live.current) setBusy(null);
    return ok;
  }

  async function connect() {
    if (!(await run("discord_connect", { webhookUrl: input.trim(), share: shares })) || !live.current) return;
    setInput("");
    setMode(null);
  }

  async function copyUrl() {
    try {
      const url = await invoke<string | null>("discord_copy_url", { owner, repo });
      if (url) await copyText(url);
      onStatus(tr("Webhook の URL をコピーしました"));
    } catch (e) {
      onStatus(tr("エラー: ") + e);
    }
  }

  const connected = !!conn && conn.source !== "none";
  const shared = conn?.source === "shared";
  /** 共有しているつなぎ先を変える時は、チームの全員の分が変わる */
  const shares = !!conn?.can_share && (shared || share);
  /** 共有しているつなぎ先は、リポジトリに書き込める人だけが変えられる */
  const canChange = !shared || !!conn?.can_share;
  const gone = !!conn?.gone || failed?.kind === "gone";

  const form = conn && (
    <form
      className="dc-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (input.trim()) void connect();
      }}
    >
      <input type="text" className="input-full" value={input} placeholder="https://discord.com/api/webhooks/..." aria-label={tr("Webhook の URL")} autoFocus={mode === "form"} autoComplete="off" spellCheck={false} onChange={(e) => setInput(e.target.value)} />
      <button type="button" className="btn-sm dc-q" aria-expanded={how} title={tr("Webhook URLの取得方法")} aria-label={tr("Webhook URLの取得方法")} onClick={() => setHow(!how)}>?</button>
      <button type="submit" className="btn-primary" disabled={!input.trim() || busy !== null}>{busy === "discord_connect" ? tr("確認中...") : tr("つなぐ")}</button>
      {mode === "form" && <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => setMode(null)}>{tr("やめる")}</button>}
      {how && (
        <ol className="dc-how">
          <li>{tr("Discordでサーバーの「サーバー設定」を開く")}</li>
          <li>{tr("「連携サービス」→「ウェブフック」を選択")}</li>
          <li>{tr("「新しいウェブフック」を作成し、通知先チャンネルを選択")}</li>
          <li>{tr("「ウェブフックURLをコピー」してここに貼り付け")}</li>
        </ol>
      )}
      {conn.can_share && !shared && (
        <span className="dc-share">
          <Switch on={share} label={tr("チームで共有する")} onChange={setShare} />
          <span>{share ? tr("チームで共有する") : tr("この端末だけで使う")}</span>
        </span>
      )}
      {shared && <span className="dc-share">{tr("⚠️ チームの全員の送り先が変わります")}</span>}
      {conn.private === false && <span className="dc-share">{tr("公開リポジトリなので、URL はこの端末だけに保存します")}</span>}
    </form>
  );

  const calls = local ? undefined : {
    registered: members.filter((m) => discordIdOf(discordIds, m.login)).length,
    members: members.length,
    onRegister: discordIdOf(discordIds, me) ? undefined : onRegister,
  };

  const more: MoreItem[] = [];
  if (connected && canChange) {
    if (!gone) more.push({ icon: "🔗", label: tr("つなぎ直す"), onClick: () => setMode("form") });
    more.push({ icon: "✕", label: tr("解除"), onClick: () => (shared ? setMode("ask") : void run("discord_disconnect")) });
  }

  const title = !conn ? null
    : gone ? tr("⚠️ Webhook が見つかりません。Discord で削除された可能性があります")
    : failed?.at ? tr("⚠️ {at} の通知を送れませんでした", { at: `${dayHead(failed.at).date} ${hhmm(failed.at)}` })
    : failed ? tr("⚠️ 送れなかった通知が {n} 件あります", { n: failed.unsent })
    : null;
  const where = !conn ? ""
    : shared ? (conn.by ? tr("{name} が登録、チームの全員が使えます", { name: nick(conn.by) }) : tr("チームの全員が使えます"))
    : conn.private === false ? tr("公開リポジトリなので、URL はこの端末だけに保存しています")
    : tr("この端末だけで使っています");

  return (
    <NoticeCard title="Discord" shared={local ? false : shared ? true : null}>
      {!conn && (readError ? <p className="ev-wait">{tr("⚠️ Discord の設定を読めませんでした: {why}", { why: readError })}</p> : <p className="ev-wait">{tr("読み込んでいます…")}</p>)}

      {conn?.exposed && (
        <div className="dc-now ng">
          <div className="dc-text">
            <b>{tr("⚠️ 公開リポジトリに、Webhook の URL が残っています")}</b>
            <small>{tr("誰でもこの URL で Discord のチャンネルに書き込めます。削除した Webhook は元に戻せません")}</small>
          </div>
          <span className="dc-buttons">
            <button type="button" className="btn-primary" disabled={busy !== null} onClick={() => run("discord_delete_exposed")}>{tr("Webhook を Discord から削除")}</button>
          </span>
        </div>
      )}

      {connected && (
        <div className={`dc-now${title ? " ng" : ""}`}>
          <span className="dc-icon" aria-hidden="true">🎮</span>
          <div className="dc-text">
            {title ? <b>{title}</b> : <b>{conn.name ? tr("「{name}」とつながっています", { name: conn.name }) : tr("つながっています")} <span className="dc-ok" aria-hidden="true">✓</span></b>}
            {failed?.message && !gone && <small className="dc-why">{translateMessage(failed.message)}</small>}
            <small>{where}</small>
          </div>
          <span className="dc-buttons">
            {failed && failed.unsent > 0 && !gone && (
              <button type="button" className="btn-primary" disabled={busy !== null} onClick={() => run("discord_resend")}>{tr("もう一度送る")}</button>
            )}
            {gone && canChange && mode === null && <button type="button" className="btn-primary" disabled={busy !== null} onClick={() => setMode("form")}>{tr("つなぎ直す")}</button>}
            {!gone && !shared && conn.can_share && <button type="button" className="btn-primary" disabled={busy !== null} onClick={() => run("discord_share")}>{tr("チームで共有")}</button>}
            {!gone && !shared && !conn.can_share && conn.private !== null && <button type="button" className="btn-sm" disabled={busy !== null} title={tr("メンバーに渡して、それぞれの端末で登録してもらう")} onClick={copyUrl}>{tr("URL をコピー")}</button>}
            {!gone && conn.link && <button type="button" className="btn-sm" onClick={() => openUrl(conn.link!)}>{tr("Discord で開く ↗")}</button>}
            {!gone && <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => run("test_discord_webhook")}>{busy === "test_discord_webhook" ? tr("送信中...") : tr("テスト送信")}</button>}
            <MoreMenu title="Discord" items={more} disabled={busy !== null} />
          </span>
          {mode === "ask" && (
            <div className="dc-ask" role="alert">
              <span>{tr("⚠️ 解除すると、チームの全員の通知が止まります")}</span>
              <button type="button" className="btn-danger" disabled={busy !== null} onClick={async () => { if (await run("discord_disconnect")) setMode(null); }}>{tr("解除する")}</button>
              <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => setMode(null)}>{tr("やめる")}</button>
            </div>
          )}
        </div>
      )}

      {conn && (!connected || mode === "form") && form}
      {/* つなぎ先はこの端末だけでも、送るイベントの設定はチームで共有している */}
      {connected && !shared && !local && <div className="nc-sub">{tr("送るイベント")} <Scope shared /></div>}
      {connected && <EventLevels config={config} read={configRead} local={local} onSave={onSaveConfig} calls={calls} />}
    </NoticeCard>
  );
}
