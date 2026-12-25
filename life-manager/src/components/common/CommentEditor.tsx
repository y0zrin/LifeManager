// 自分のコメントの編集（#567）。PC はコメントの中の欄、スマホは下から出る板。書きかけは、書く欄（新しいコメント）と分けて持つ
import { useEffect, useRef, useState } from "react";
import { usePhone } from "../../hooks/usePhone";
import { tr } from "../../lib/i18n";
import { isEnter, isEscape } from "../../lib/keys";
import { MentionTextarea } from "./MentionTextarea";
import { MobileSheet } from "./MobileSheet";

interface Draft {
  id: number;
  /** 編集を始めたときの文 */
  base: string;
  text: string;
}

export interface CommentEdit {
  /** 編集しているコメント（なければ null） */
  draft: Draft | null;
  busy: boolean;
  error: string | null;
  start: (id: number, body: string) => void;
  setText: (text: string) => void;
  /** 欄を閉じる。変えた文は残し、もう一度開くと続きから書ける */
  hide: () => void;
  /** 編集をやめる（変えた文は捨てる） */
  cancel: () => void;
  submit: () => Promise<void>;
}

/** save が失敗したら、欄を開いたまま理由を出す（書いた文が消えないように）。scope（Issue の番号など）が変わったら、編集をやめる */
export function useCommentEdit(save: (id: number, text: string, base: string) => Promise<void>, scope: string | number): CommentEdit {
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const kept = useRef(new Map<number, Draft>());
  useEffect(() => {
    kept.current.clear();
    setDraft(null);
    setError(null);
  }, [scope]);

  const keep = () => {
    if (draft && draft.text !== draft.base) kept.current.set(draft.id, draft);
  };
  const close = (id: number) => {
    kept.current.delete(id);
    setDraft((cur) => (cur?.id === id ? null : cur));
    setError(null);
  };
  return {
    draft,
    busy,
    error,
    start(id, body) {
      if (busy) return;
      keep();
      setError(null);
      setDraft(kept.current.get(id) ?? { id, base: body, text: body });
    },
    setText: (text) => setDraft((cur) => cur && { ...cur, text }),
    hide() {
      if (busy) return;
      keep();
      setDraft(null);
    },
    cancel() {
      if (draft && !busy) close(draft.id);
    },
    async submit() {
      if (!draft || busy || !draft.text.trim()) return;
      if (draft.text === draft.base) return close(draft.id);
      setBusy(true);
      setError(null);
      try {
        await save(draft.id, draft.text, draft.base);
        close(draft.id);
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
  };
}

export function CommentEditor({ edit, first }: { edit: CommentEdit; first?: string[] }) {
  const phone = usePhone();
  const area = useRef<HTMLTextAreaElement>(null);
  const { draft, busy, error } = edit;
  const id = draft?.id;
  // 開いたら、文の終わりから書けるように
  useEffect(() => {
    const ta = area.current;
    if (id === undefined || !ta) return;
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
  }, [id]);
  if (!draft) return null;

  const field = (
    <MentionTextarea
      ref={area}
      className={phone ? "m-field" : "textarea-full"}
      rows={phone ? 4 : Math.min(12, draft.text.split("\n").length + 1)}
      value={draft.text}
      first={first}
      aria-label={tr("コメントを編集")}
      onText={edit.setText}
      onKeyDown={(e) => {
        if (isEnter(e) && (e.ctrlKey || e.metaKey)) void edit.submit();
        // 欄だけを閉じる（Issue の詳細は閉じない）
        if (isEscape(e)) {
          e.stopPropagation();
          edit.hide();
        }
      }}
    />
  );
  const save = (
    <button type="button" className={phone ? "m-go" : "btn-primary"} disabled={busy || !draft.text.trim()} onClick={() => void edit.submit()}>
      {busy ? tr("保存中...") : tr("保存")}
    </button>
  );
  const stop = <button type="button" className={phone ? "m-sub" : "btn-sm"} disabled={busy} onClick={edit.cancel}>{tr("やめる")}</button>;
  const failed = error && <p className="comment-edit-error" role="alert">{error}</p>;
  if (phone) {
    return (
      <MobileSheet open title={tr("コメントを編集")} onClose={edit.hide} footer={<>{stop}{save}</>}>
        <div className="m-form">{field}{failed}</div>
      </MobileSheet>
    );
  }
  return (
    <div className="comment-edit">
      {field}
      {failed}
      <div className="comment-edit-actions">{save}{stop}</div>
    </div>
  );
}
