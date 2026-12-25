import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { usePhone } from "../../hooks/usePhone";
import { cleanDiscordId } from "../../lib/discordIds";
import { cleanNickname, lastNickname, nicknameOf, NICKNAME_MAX } from "../../lib/nickname";
import { tr } from "../../lib/i18n";
import { MobileSheet } from "./MobileSheet";
import { PersonName } from "./PersonName";

interface MyNicknameProps {
  login: string;
  /** 登録してある Discord のユーザー ID（なければ ""） */
  discordId: string;
  /** 公開リポジトリか（誰でも読めることを書く） */
  isPublic: boolean;
  /** 開いてすぐ入力できるようにする（オーバービューの「＋ ニックネーム」・Discord の「自分の登録」から来たとき） */
  start: "nickname" | "discord" | null;
  onSave: (name: string) => Promise<void>;
  onSaveDiscordId: (id: string) => Promise<void>;
  /** 行の左（顔）と右（権限） */
  face: ReactNode;
  role: ReactNode;
}

/** 設定 → 接続「メンバー」の自分の行。ここでニックネーム（#267）と Discord のユーザー ID（#589）を登録する。スマホは、行を押すと下から入力欄を出す */
export function MyNickname({ login, discordId, isPublic, start, onSave, onSaveDiscordId, face, role }: MyNicknameProps) {
  const phone = usePhone();
  const [open, setOpen] = useState(!!start);
  // 触るまでは null（あとから読み込まれた値が、そのまま入る）
  const [draft, setDraft] = useState<string | null>(null);
  const [idDraft, setIdDraft] = useState<string | null>(null);
  const [how, setHow] = useState(false);
  const [busy, setBusy] = useState(false);
  const nameInput = useRef<HTMLInputElement>(null);
  const idInput = useRef<HTMLInputElement>(null);
  const current = nicknameOf(login);
  // まだ登録していなければ、別のリポジトリで登録した名前を入れておく
  const value = draft ?? (current || lastNickname(login));
  const name = cleanNickname(value);
  const idValue = idDraft ?? discordId;
  const id = cleanDiscordId(idValue);
  const wrongId = !!idValue.trim() && !id;
  const same = name === current && id === discordId;

  useEffect(() => {
    if (!start || phone) return;
    const input = start === "discord" ? idInput.current : nameInput.current;
    input?.scrollIntoView({ block: "center" });
    input?.focus();
  }, [start, phone]);

  const save = async () => {
    if (busy || same || wrongId) return;
    setBusy(true);
    try {
      // 同じファイルなので、続けて書く
      if (name !== current) {
        await onSave(name);
        setDraft(name);
      }
      if (id !== discordId) {
        await onSaveDiscordId(id);
        setIdDraft(id);
      }
      setOpen(false);
    } catch {
      // 理由は、画面の知らせに出ている。書いたものは残す
    } finally {
      setBusy(false);
    }
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    void save();
  };
  const nameField = (className: string) => (
    <input ref={nameInput} className={className} value={value} maxLength={NICKNAME_MAX} placeholder={tr("ニックネーム")} aria-label={tr("自分のニックネーム")}
      onChange={(e) => setDraft(e.target.value)} disabled={busy} autoFocus={phone && start !== "discord"} />
  );
  const idField = (className: string) => (
    <>
      <input ref={idInput} className={className} value={idValue} inputMode="numeric" autoComplete="off" placeholder="123456789012345678" aria-label={tr("自分の Discord のユーザー ID")} aria-invalid={wrongId}
        onChange={(e) => setIdDraft(e.target.value)} disabled={busy} autoFocus={phone && start === "discord"} />
      <button type="button" className="btn-sm dc-q" aria-expanded={how} title={tr("ユーザー ID の調べ方")} aria-label={tr("ユーザー ID の調べ方")} onClick={() => setHow(!how)}>?</button>
    </>
  );
  const idNotes = (
    <>
      {wrongId && <p className="team-note team-nick-note">{tr("⚠️ Discord のユーザー ID は、17〜20 桁の数字です")}</p>}
      {how && (
        <ol className="dc-how team-nick-note">
          <li>{tr("Discord の設定 →「詳細設定」で「開発者モード」をオンにする")}</li>
          <li>{tr("自分のアイコンを右クリック（スマホは長押し）して「ユーザー ID をコピー」")}</li>
        </ol>
      )}
    </>
  );
  const note = isPublic && <p className="team-note team-nick-note">{tr("公開リポジトリなので、誰でも読めます。消しても変更の履歴に残ります")}</p>;

  if (phone) {
    const close = () => {
      setOpen(false);
      setDraft(null);
      setIdDraft(null);
    };
    return (
      <>
        <button type="button" className="team-row team-me" onClick={() => setOpen(true)}>
          {face}
          <span className="team-row-main"><PersonName login={login} /><small>{tr("（あなた）")}</small></span>
          {discordId && <span className="team-discord" title={tr("Discord で呼ばれます")}>🎮 Discord</span>}
          {!current ? <span className="nick-add">{tr("＋ ニックネーム")}</span> : !discordId && <span className="nick-add">{tr("＋ Discord")}</span>}
          {role}
        </button>
        <MobileSheet open={open} title={tr("自分の登録")} onClose={close}
          footer={
            <>
              <button type="button" className="m-sub" onClick={close}>{tr("やめる")}</button>
              <button type="button" className="m-go" disabled={busy || same || wrongId} onClick={() => void save()}>{busy ? tr("保存中...") : tr("保存")}</button>
            </>
          }>
          <form className="m-form" onSubmit={submit}>
            <span className="team-id-label">{tr("ニックネーム")}</span>
            {nameField("m-field")}
            <span className="team-id-label">{tr("Discord のユーザー ID")}</span>
            <span className="team-id-row">{idField("m-field")}</span>
            {idNotes}
            {note}
            <button type="submit" hidden />
          </form>
        </MobileSheet>
      </>
    );
  }
  return (
    <form className="team-row team-me" onSubmit={submit}>
      {face}
      <span className="team-row-main">
        {nameField("team-nick")}
        <span className="person-login">{login}{tr("（あなた）")}</span>
      </span>
      <button type="submit" className="btn-sm" disabled={busy || same || wrongId}>{busy ? tr("保存中...") : tr("保存")}</button>
      {role}
      <span className="team-id-row team-nick-note">
        <span className="team-id-label">🎮 {tr("Discord のユーザー ID")}</span>
        {idField("team-nick")}
      </span>
      {idNotes}
      {note}
    </form>
  );
}
