// コメントの見出しの行に置く操作（#566）。PC は字のボタン、スマホは「⋯」を押すと下から出る。一覧は長くしない
import { useState } from "react";
import { usePhone } from "../../hooks/usePhone";
import { tr } from "../../lib/i18n";
import { nick } from "../../lib/nickname";
import { MobileSheet, SheetOption } from "./MobileSheet";

interface CommentActionsProps {
  /** 書いた人（GitHub のユーザー名） */
  login: string;
  me: string;
  onReply?: () => void;
  /** 編集（自分のコメントで、編集できるときだけ渡す。#567） */
  onEdit?: () => void;
}

export function CommentActions({ login, me, onReply, onEdit }: CommentActionsProps) {
  const phone = usePhone();
  const [open, setOpen] = useState(false);
  if (!onReply && !onEdit) return null;
  if (!phone) {
    return (
      <span className="comment-acts">
        {onEdit && <button type="button" className="comment-act" onClick={onEdit}>{tr("編集")}</button>}
        {onReply && <button type="button" className="comment-act" onClick={onReply}>{tr("返事")}</button>}
      </span>
    );
  }
  const pick = (run: () => void) => () => {
    setOpen(false);
    run();
  };
  const mine = login.toLowerCase() === me.toLowerCase();
  return (
    <>
      <button type="button" className="comment-more" aria-label={tr("ほかの操作")} onClick={() => setOpen(true)}>⋯</button>
      <MobileSheet open={open} title={mine ? tr("自分のコメント") : tr("{name} のコメント", { name: nick(login) })} onClose={() => setOpen(false)}>
        {onReply && <SheetOption icon="💬" onClick={pick(onReply)}>{tr("返事を書く")}</SheetOption>}
        {onEdit && <SheetOption icon="✏️" onClick={pick(onEdit)}>{tr("コメントを編集")}</SheetOption>}
      </MobileSheet>
    </>
  );
}
