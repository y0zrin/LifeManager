import { Fragment, useMemo, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { parseMarkdown, type Block, type Inline, type ListItem } from "../../lib/markdown";
import { tr } from "../../lib/i18n";
import { nick, nickFull } from "../../lib/nickname";

// Issue の本文とコメントの Markdown を整えて出す（#339）。HTML としては読まず、React の要素に組み立てる。
// リンクと画像はブラウザで開く。押しても、まわりの onClick（本文を直す欄にする）には伝えない。
// href は付けない（中ボタンや右クリックのメニューから、アプリの窓の中で外のページを開かないように。ほかの画面のリンクも button で開いている）

interface MarkdownProps {
  text: string;
  /** #12 を押したとき（なければ文字のまま） */
  onOpenIssue?: (n: number) => void;
  /** チェックを押したとき（本文の頭から何番目の「- [ ]」か）。なければ押せない */
  onToggleTask?: (index: number) => void;
  /** 保存中（チェックを押せない） */
  busy?: boolean;
  className?: string;
}

function openLink(e: MouseEvent | KeyboardEvent, url: string) {
  e.preventDefault();
  e.stopPropagation();
  openUrl(url).catch(() => {});
}

/** ブラウザで開くリンク（キーボードでも Enter で開ける） */
function linkProps(url: string, className: string) {
  return {
    role: "link",
    tabIndex: 0,
    className,
    title: url,
    onClick: (e: MouseEvent) => openLink(e, url),
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key === "Enter") openLink(e, url);
    },
  };
}

export function Markdown({ text, onOpenIssue, onToggleTask, busy = false, className }: MarkdownProps) {
  const blocks = useMemo(() => parseMarkdown(text), [text]);

  const inline = (nodes: Inline[], inLink = false): ReactNode =>
    nodes.map((n, i) => {
      switch (n.t) {
        case "text":
          return <Fragment key={i}>{n.v}</Fragment>;
        case "br":
          return <br key={i} />;
        case "code":
          return <code key={i}>{n.v}</code>;
        case "strong":
          return <strong key={i}>{inline(n.c, inLink)}</strong>;
        case "em":
          return <em key={i}>{inline(n.c, inLink)}</em>;
        case "del":
          return <del key={i}>{inline(n.c, inLink)}</del>;
        case "link":
          // リンクの中のリンク（[https://…](https://…) など）は文字にする
          return inLink ? (
            <Fragment key={i}>{inline(n.c, true)}</Fragment>
          ) : (
            <a key={i} {...linkProps(n.href, "gfm-link")}>
              {inline(n.c, true)}
            </a>
          );
        case "img":
          return inLink ? (
            <Fragment key={i}>{n.alt}</Fragment>
          ) : (
            <a key={i} {...linkProps(n.src, "gfm-img")}>
              🖼 {n.alt || tr("画像")}
            </a>
          );
        case "issue":
          return onOpenIssue && !inLink ? (
            <button
              key={i}
              type="button"
              className="gfm-ref"
              onClick={(e) => {
                e.stopPropagation();
                onOpenIssue(n.n);
              }}
            >
              #{n.n}
            </button>
          ) : (
            <Fragment key={i}>#{n.n}</Fragment>
          );
        case "mention":
          return (
            <span key={i} className="gfm-mention" title={nickFull(n.login)}>
              @{nick(n.login)}
            </span>
          );
      }
    });

  const item = (it: ListItem, key: number): ReactNode => {
    if (!it.task) return <li key={key}>{it.blocks.map(block)}</li>;
    const { checked, index } = it.task;
    const canToggle = index !== null && !!onToggleTask;
    // 1 つ目の段落はチェックの横に、ほかは下に
    const [first, ...rest] = it.blocks[0]?.t === "p" ? it.blocks : [null, ...it.blocks];
    return (
      <li key={key} className={`gfm-task${checked ? " done" : ""}`}>
        <label
          className="gfm-task-line"
          style={{ cursor: canToggle && !busy ? "pointer" : "default" }}
          onClick={(e) => {
            e.preventDefault();
            if (!canToggle) return;
            e.stopPropagation();
            if (!busy && index !== null) onToggleTask?.(index);
          }}
        >
          <input type="checkbox" className="task-checkbox" checked={checked} readOnly disabled={!canToggle || busy} />
          {first && first.t === "p" && <span className="gfm-task-text">{inline(first.c)}</span>}
        </label>
        {rest.map((b, k) => b && block(b, k))}
      </li>
    );
  };

  const block = (b: Block, key: number): ReactNode => {
    switch (b.t) {
      case "heading":
        return (
          <div key={key} className={`gfm-h gfm-h${Math.min(b.level, 4)}`} role="heading" aria-level={b.level}>
            {inline(b.c)}
          </div>
        );
      case "p":
        return (
          <p key={key} className="gfm-p">
            {inline(b.c)}
          </p>
        );
      case "list": {
        const tasks = b.items.some((it) => it.task);
        const cls = `gfm-list${tasks ? " gfm-tasks" : ""}`;
        return b.ordered ? (
          <ol key={key} className={cls} start={b.start === 1 ? undefined : b.start}>
            {b.items.map(item)}
          </ol>
        ) : (
          <ul key={key} className={cls}>
            {b.items.map(item)}
          </ul>
        );
      }
      case "quote":
        return (
          <blockquote key={key} className="gfm-quote">
            {b.blocks.map(block)}
          </blockquote>
        );
      case "code":
        return (
          <pre key={key} className="gfm-pre">
            <code>{b.v}</code>
          </pre>
        );
      case "table":
        return (
          <div key={key} className="gfm-table">
            <table>
              <thead>
                <tr>
                  {b.head.map((c, k) => (
                    <th key={k} style={{ textAlign: b.align[k] ?? undefined }}>
                      {inline(c)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {b.rows.map((row, r) => (
                  <tr key={r}>
                    {row.map((c, k) => (
                      <td key={k} style={{ textAlign: b.align[k] ?? undefined }}>
                        {inline(c)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
      case "hr":
        return <hr key={key} className="gfm-hr" />;
    }
  };

  return <div className={`gfm${className ? ` ${className}` : ""}`}>{blocks.map(block)}</div>;
}
