import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { usePhone } from "../../hooks/usePhone";
import { cleanNickname, lastNickname, nicknameOf, NICKNAME_MAX } from "../../lib/nickname";
import { tr } from "../../lib/i18n";
import { MobileSheet } from "./MobileSheet";
import { PersonName } from "./PersonName";

interface MyNicknameProps {
  login: string;
  /** 公開リポジトリか（誰でも読めることを書く） */
  isPublic: boolean;
  /** 開いてすぐ入力できるようにする（オーバービューの「＋ ニックネーム」から来たとき） */
  start: boolean;
  onSave: (name: string) => Promise<void>;
  /** 行の左（顔）と右（権限） */
  face: ReactNode;
  role: ReactNode;
}

/** 設定 → 接続「メンバー」の自分の行。ここでニックネームを登録する（#267）。スマホは、行を押すと下から入力欄を出す */
export function MyNickname({ login, isPublic, start, onSave, face, role }: MyNicknameProps) {
  const phone = usePhone();
  const [open, setOpen] = useState(start);
  // 触るまでは null（あとから読み込まれたニックネームが、そのまま入る）
  const [draft, setDraft] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const current = nicknameOf(login);
  // まだ登録していなければ、別のリポジトリで登録した名前を入れておく
  const value = draft ?? (current || lastNickname(login));
  const name = cleanNickname(value);
  const same = name === current;

  useEffect(() => {
    if (!start || phone) return;
    input.current?.scrollIntoView({ block: "center" });
    input.current?.focus();
  }, [start, phone]);

  const save = async () => {
    if (busy || same) return;
    setBusy(true);
    try {
      await onSave(name);
      setDraft(name);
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
  const field = (className: string) => (
    <input ref={input} className={className} value={value} maxLength={NICKNAME_MAX} placeholder={tr("ニックネーム")} aria-label={tr("自分のニックネーム")}
      onChange={(e) => setDraft(e.target.value)} disabled={busy} autoFocus={phone} />
  );
  const note = isPublic && <p className="team-note team-nick-note">{tr("公開リポジトリなので、誰でも読めます。消しても変更の履歴に残ります")}</p>;

  if (phone) {
    const close = () => {
      setOpen(false);
      setDraft(null);
    };
    return (
      <>
        <button type="button" className="team-row team-me" onClick={() => setOpen(true)}>
          {face}
          <span className="team-row-main"><PersonName login={login} /><small>{tr("（あなた）")}</small></span>
          {!current && <span className="nick-add">{tr("＋ ニックネーム")}</span>}
          {role}
        </button>
        <MobileSheet open={open} title={tr("自分のニックネーム")} onClose={close}
          footer={
            <>
              <button type="button" className="m-sub" onClick={close}>{tr("やめる")}</button>
              <button type="button" className="m-go" disabled={busy || same} onClick={() => void save()}>{busy ? tr("保存中...") : tr("保存")}</button>
            </>
          }>
          <form className="m-form" onSubmit={submit}>
            {field("m-field")}
            {note}
          </form>
        </MobileSheet>
      </>
    );
  }
  return (
    <form className="team-row team-me" onSubmit={submit}>
      {face}
      <span className="team-row-main">
        {field("team-nick")}
        <span className="person-login">{login}{tr("（あなた）")}</span>
      </span>
      <button type="submit" className="btn-sm" disabled={busy || same}>{busy ? tr("保存中...") : tr("保存")}</button>
      {role}
      {note}
    </form>
  );
}
