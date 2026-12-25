import type { CSSProperties } from "react";
import { ago } from "../../lib/pulls";
import { canComeLater, NOTICE_COLORS, noticeAction, type Notice } from "../../lib/notices";
import { NoticeFace } from "./NoticeFace";
import { tr, trx } from "../../lib/i18n";

interface NoticeToastsProps {
  /** 出している知らせ（新しい順。3 つまで） */
  notices: Notice[];
  /** 出していない残りの数（「ほか N 件」） */
  more: number;
  /** act なら、ボタンの操作（返事を書く・レビューする・答える）まで進む */
  onOpen: (n: Notice, act: boolean) => void;
  onClose: (id: string) => void;
  /** 1 時間後にもう一度出す */
  onLater: (n: Notice) => void;
  /** 「🔔 通知で見る」（りれきを開く） */
  onOpenHistory?: () => void;
}

/**
 * すべり込む知らせ（アプリの窓の外の、通知の窓。アプリの中に出すときも同じ形）。
 * × か、押して開くまで残る（StudentDB と同じ）。🆘 は赤く目立たせる
 */
export function NoticeToasts({ notices, more, onOpen, onClose, onLater, onOpenHistory }: NoticeToastsProps) {
  return (
    <div className="nt-toasts" role="log" aria-live="polite">
      {notices.map((n) => (
        <div key={n.id} className={`nt-toast k-${n.kind}`} style={{ "--k": NOTICE_COLORS[n.kind] } as CSSProperties}>
          <NoticeFace notice={n} />
          <div className="nt-toast-body">
            <button type="button" className="nt-toast-title" onClick={() => onOpen(n, false)} title={tr("開く")}>{n.title}</button>
            {n.who && n.ref && <div className="nt-toast-ref">{n.ref}</div>}
            {n.body && <div className="nt-toast-text">{n.body}</div>}
            <div className="nt-toast-actions">
              {n.target && <button type="button" className="btn-primary nt-toast-open" onClick={() => onOpen(n, true)}>{noticeAction(n) ?? tr("開く")}</button>}
              {canComeLater(n) && <button type="button" className="btn-sm" onClick={() => onLater(n)}>{tr("1 時間後に出す")}</button>}
              <span className="nt-toast-when">{ago(n.at)}</span>
            </div>
          </div>
          <button type="button" className="nt-toast-x" onClick={() => onClose(n.id)} aria-label={tr("閉じる")} title={tr("閉じる")}>×</button>
        </div>
      ))}
      {more > 0 && (
        <button type="button" className="nt-toast-more" onClick={onOpenHistory}>
          {trx("ほか {more} 件 ・ 🔔 通知で見る", { more })}
        </button>
      )}
    </div>
  );
}
