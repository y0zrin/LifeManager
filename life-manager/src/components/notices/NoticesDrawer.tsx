import { nickMentions } from "../../lib/nickname";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { NOTICE_COLORS, NOTICE_LABELS, dayHead, groupNotices, hhmm, noticeAction, noticeGroups, noticeLine, type Notice } from "../../lib/notices";
import { parseHelp } from "../../lib/help";
import { isEscape } from "../../lib/keys";
import { HelpContextBox } from "./HelpParts";
import { NoticeFace } from "./NoticeFace";
import { tr } from "../../lib/i18n";

interface NoticesDrawerProps {
  /** りれき（新しい順） */
  notices: Notice[];
  /** ローカルのプロジェクトか（起きない知らせの絞り込みを出さない） */
  local?: boolean;
  /** act なら、ボタンの操作（返事を書く・レビューする・答える）まで進む */
  onOpen: (n: Notice, act: boolean) => void;
  onClose: () => void;
}

/** 日ごとのまとまり（新しい日から） */
function byDay(list: Notice[]): { day: string; items: Notice[] }[] {
  const out: { day: string; items: Notice[] }[] = [];
  for (const n of list) {
    const d = new Date(n.at);
    const day = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
    const last = out[out.length - 1];
    if (last?.day === day) last.items.push(n);
    else out.push({ day, items: [n] });
  }
  return out;
}

/**
 * 🔔 通知（上のバーの右から出る欄）: 届いた知らせを日ごとに残す（60 日まで。この PC に）。種類で絞れる。
 * 同じ日の、同じタスク・プルリクの通知は 1 行にまとめる（#591）。
 * 押すと、そのときの詳しい中身（助けてのメッセージ・添えたようす）と、返事を書く・開く。未読の数は出さない
 */
export function NoticesDrawer({ notices, local = false, onOpen, onClose }: NoticesDrawerProps) {
  const groups = noticeGroups(local);
  const [group, setGroup] = useState("all");
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [box, setBox] = useState<CSSProperties>({});
  const ref = useRef<HTMLElement | null>(null);

  // 上のバーのすぐ下から、画面（サイドバーを除く）の下の端まで
  useLayoutEffect(() => {
    const place = () => {
      const main = document.querySelector(".app-main")?.getBoundingClientRect();
      const bar = document.querySelector(".app-main > .topbar")?.getBoundingClientRect();
      if (!main || !bar) return;
      setBox({ top: bar.bottom, right: Math.max(0, window.innerWidth - main.right), bottom: Math.max(0, window.innerHeight - main.bottom) });
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, []);

  // Esc と、欄の外を押したら閉じる（🔔 は、押すと閉じる・開くを切り替えるので除く）
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isEscape(e)) onClose();
    };
    const onDown = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (ref.current?.contains(t) || t.closest?.(".nt-bell")) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onDown);
    };
  }, [onClose]);

  const kinds = groups.find((g) => g.key === group)?.kinds ?? null;
  const shown = useMemo(() => (kinds ? notices.filter((n) => kinds.includes(n.kind)) : notices), [notices, kinds]);
  const days = useMemo(() => byDay(shown), [shown]);

  return (
    <aside ref={ref} className="nt-drawer" style={box} role="dialog" aria-label={tr("通知")}>
      <div className="nt-drawer-head">
        <h2>{tr("🔔 通知")}</h2>
        <button type="button" className="nt-drawer-x" onClick={onClose} aria-label={tr("閉じる")} title={tr("閉じる（Esc）")}>×</button>
      </div>
      <div className="nt-chips" role="group" aria-label={tr("表示する通知")}>
        {groups.map((g) => (
          <button key={g.key} type="button" className={`nt-chip${group === g.key ? " on" : ""}`} aria-pressed={group === g.key} onClick={() => setGroup(g.key)}>
            {g.label}
          </button>
        ))}
      </div>
      <div className="nt-list">
        {days.length === 0 && (
          <p className="nt-empty">
            {notices.length === 0
              ? tr("まだ通知はありません")
              : tr("この種類の通知はまだありません")}
          </p>
        )}
        {days.map(({ day, items }) => {
          const head = dayHead(items[0].at);
          return (
            <section key={day} className="nt-day">
              <h3 className="nt-day-head">
                <b>{head.date}</b>
                <small>{head.dow}</small>
                {head.rel && <span className="nt-day-rel">{head.rel}</span>}
              </h3>
              <ul>
                {groupNotices(items).map((g) => {
                  const [n] = g.items;
                  const many = g.items.length > 1;
                  const key = `${day}:${g.key}`;
                  const open = openKey === key;
                  const act = noticeAction(n);
                  return (
                    <li key={key} className={`nt-item${open ? " open" : ""}`} style={{ "--k": NOTICE_COLORS[n.kind] } as CSSProperties}>
                      <button type="button" className="nt-item-sum" onClick={() => setOpenKey(open ? null : key)} aria-expanded={open}>
                        <span className="nt-item-time">{hhmm(n.at)}</span>
                        <NoticeFace notice={n} />
                        <span className="nt-item-main">
                          <b>{many ? n.ref ?? n.title : n.title}{many && <small className="nt-item-count">{tr("{n} 件", { n: g.items.length })}</small>}</b>
                          {many ? <span>{noticeLine(n)}</span> : <>
                            {n.who && n.ref && <span>{n.ref}</span>}
                            {n.body && <span>{n.body.split("\n")[0]}</span>}
                          </>}
                        </span>
                        <span className="nt-item-car" aria-hidden="true">{open ? "⌄" : "›"}</span>
                      </button>
                      {open && (
                        <div className="nt-item-detail">
                          {many ? (
                            <ul className="nt-item-lines">
                              {g.items.map((x) => (
                                <li key={x.id}>
                                  <div className="nt-item-line"><time>{hhmm(x.at)}</time><span aria-hidden="true">{x.icon}</span><span>{noticeLine(x)}</span></div>
                                  {x.kind === "help" && <NoticeMessage notice={x} />}
                                </li>
                              ))}
                            </ul>
                          ) : (
                            <>
                              <div className="nt-item-kind">{NOTICE_LABELS[n.kind]}</div>
                              <NoticeMessage notice={n} />
                            </>
                          )}
                          {n.target && (
                            <div className="nt-item-buttons">
                              {act && <button type="button" className="btn-primary" onClick={() => onOpen(n, true)}>{act}</button>}
                              <button type="button" className={act ? "btn-sm" : "btn-primary"} onClick={() => onOpen(n, false)}>{tr("開く ›")}</button>
                            </div>
                          )}
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          );
        })}
      </div>
    </aside>
  );
}

/** 通知の詳しい中身: 🆘 はメッセージと添えたようす、ほかは書いた文 */
function NoticeMessage({ notice: n }: { notice: Notice }) {
  const help = n.kind === "help" && n.detail ? parseHelp(n.detail) : null;
  if (help) {
    return (
      <>
        {help.message && <div className="nt-item-msg">{nickMentions(help.message)}</div>}
        <HelpContextBox items={help.items} log={help.log} title={tr("いっしょに送られたもの")} />
      </>
    );
  }
  if (n.detail) return <div className="nt-item-msg">{nickMentions(n.detail)}</div>;
  return n.body ? <div className="nt-item-note">{n.body}</div> : null;
}
