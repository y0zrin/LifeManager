// @ を入力すると、チームの仲間の候補が出るコメントの欄（#565）。PC は欄の下の一覧（↑ ↓ と Enter、クリック）、スマホは横に並ぶボタン
import { createContext, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject, type TextareaHTMLAttributes } from "react";
import { usePhone } from "../../hooks/usePhone";
import { isComposing } from "../../lib/keys";
import { tr } from "../../lib/i18n";
import { applyMention, mentionAt, mentionCandidates, type MentionToken } from "../../lib/mention";
import type { GitHubUser } from "../../lib/types";
import { Avatar } from "./Avatar";
import { PersonName } from "./PersonName";

/** @ で呼べる人（自分のほかの、リポジトリの仲間） */
export const MentionContext = createContext<GitHubUser[]>([]);

interface MentionTextareaProps extends Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "value" | "onChange"> {
  value: string;
  onText: (text: string) => void;
  /** 先に並べる人（この会話にいる人の、ユーザー名） */
  first?: string[];
  ref?: RefObject<HTMLTextAreaElement | null>;
}

export function MentionTextarea({ value, onText, first, ref, onKeyDown, ...rest }: MentionTextareaProps) {
  const people = useContext(MentionContext);
  const phone = usePhone();
  const own = useRef<HTMLTextAreaElement>(null);
  const area = ref ?? own;
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const [token, setToken] = useState<MentionToken | null>(null);
  const [index, setIndex] = useState(0);
  /** Esc で閉じた @ の位置（同じ @ では、もう出さない） */
  const closed = useRef(-1);
  const composing = useRef(false);
  /** 名前を入れたあとに置くカーソルの位置 */
  const caret = useRef<number | null>(null);

  // 送ったあとなど、欄の文が外で変わったら出さない
  const live = token && value.slice(token.start + 1, token.end) === token.query && /^[@＠]$/.test(value[token.start] ?? "") ? token : null;
  const found = live ? mentionCandidates(live.query, people, first) : [];
  const open = found.length > 0;
  const on = Math.min(index, found.length - 1);

  function track(ta: HTMLTextAreaElement) {
    const next = ta.selectionStart === ta.selectionEnd ? mentionAt(ta.value, ta.selectionEnd) : null;
    if (next && next.start === closed.current) return setToken(null);
    closed.current = -1;
    if (next?.start !== token?.start || next?.query !== token?.query) setIndex(0);
    setToken(next);
  }

  function pick(login: string) {
    const ta = area.current;
    if (!ta || !live) return;
    // PC で変換の途中に押した時は、先に変換を終わらせる（終わらせずに文を入れ替えると、変換中の字がもう一度入ることがある）。
    // スマホは、欄を離れるとキーボードが閉じるので、そのまま入れ替える
    if (composing.current && !phone) ta.blur();
    const next = applyMention(ta.value, mentionAt(ta.value, ta.selectionEnd) ?? live, login);
    caret.current = next.caret;
    setToken(null);
    onText(next.text);
  }

  useLayoutEffect(() => {
    if (caret.current === null || !area.current) return;
    area.current.focus();
    area.current.setSelectionRange(caret.current, caret.current);
    caret.current = null;
  });

  useEffect(() => {
    if (open) list.current?.scrollIntoView({ block: "nearest" });
  }, [open]);
  useEffect(() => {
    list.current?.children[on]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [on]);

  function handleKey(e: KeyboardEvent<HTMLTextAreaElement>) {
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey;
    if (open && plain && !isComposing(e)) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setIndex((on + (e.key === "ArrowDown" ? 1 : found.length - 1)) % found.length);
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        pick(found[on].login);
        return;
      }
      if (e.key === "Escape") {
        // 候補だけを閉じる（タスクの詳細は閉じない）
        e.preventDefault();
        e.stopPropagation();
        closed.current = live!.start;
        setToken(null);
        return;
      }
    }
    onKeyDown?.(e);
  }

  return (
    <>
      <textarea
        {...rest}
        ref={area}
        value={value}
        aria-autocomplete="list"
        aria-controls={open ? id : undefined}
        aria-activedescendant={open ? `${id}-${on}` : undefined}
        onChange={(e) => {
          onText(e.target.value);
          track(e.target);
        }}
        onSelect={(e) => track(e.currentTarget)}
        onCompositionStart={() => (composing.current = true)}
        onCompositionEnd={() => (composing.current = false)}
        onBlur={() => setToken(null)}
        onKeyDown={handleKey}
      />
      {open && (
        // 押しても、欄からフォーカスを外さない（スマホのキーボードを出したままにする）
        <div className="mention-list" role="listbox" id={id} ref={list} aria-label={tr("呼ぶ人")} onMouseDown={(e) => e.preventDefault()}>
          {found.map((p, i) => (
            <button key={p.login} type="button" role="option" id={`${id}-${i}`} aria-selected={i === on} tabIndex={-1} className={`mention-item${i === on ? " on" : ""}`} onMouseMove={() => i !== on && setIndex(i)} onClick={() => pick(p.login)}>
              <Avatar login={p.login} url={p.avatar_url} className="avatar-md" />
              <span className="mention-name"><PersonName login={p.login} /></span>
            </button>
          ))}
        </div>
      )}
    </>
  );
}
