import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useDismiss } from "../../hooks/useDismiss";
import { usePhone } from "../../hooks/usePhone";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { buildDailyReport, journalHtml, mailtoUrl, parseJournal } from "../../lib/dailyReport";
import { tr } from "../../lib/i18n";
import { copyText } from "../../lib/clipboard";

/** 日報を送る先・ファイルの書き出し（ローカルのプロジェクトのときだけ App が渡す。4-6 #154） */
export interface JournalShareActions {
  onDiscord: (text: string) => Promise<void>;
  onSaveMarkdown: (date: string, md: string) => Promise<void>;
  onStatus: (message: string) => void;
}

interface JournalShareProps extends JournalShareActions {
  date: string;
  /** 画面に出している日誌（ノートは、書いているものに入れ替えたもの） */
  journal: string;
  user: string;
}

/** 印刷に使っている枠（次に印刷するときと、画面を離れるときに外す） */
let printFrame: HTMLIFrameElement | null = null;

function removePrintFrame() {
  printFrame?.remove();
  printFrame = null;
}

/** HTML を、画面に見えない枠に入れて印刷の窓を出す（「PDF に保存」を選ぶ） */
function printHtml(html: string) {
  removePrintFrame();
  const frame = document.createElement("iframe");
  frame.className = "jv-print-frame";
  frame.setAttribute("aria-hidden", "true");
  frame.onload = () => {
    const w = frame.contentWindow;
    if (!w) return;
    // 印刷の窓は、保存する名前の初めの値を、アプリの窓の題から決める。印刷の窓を出す間だけ、枠の題（日誌_日付）にする（6-17 #375）
    const appTitle = document.title;
    document.title = w.document.title || appTitle;
    w.addEventListener("afterprint", () =>
      setTimeout(() => {
        document.title = appTitle;
        if (frame === printFrame) removePrintFrame();
      }, 0),
    );
    w.focus();
    w.print();
  };
  frame.srcdoc = html;
  printFrame = frame;
  document.body.appendChild(frame);
}

/** 日誌の「📤 日報を送る ▾」と「💾 ファイルで出す ▾」 */
export function JournalShare({ date, journal, user, onDiscord, onSaveMarkdown, onStatus }: JournalShareProps) {
  const [open, setOpen] = useState<"send" | "file" | "sheet" | null>(null);
  const [busy, setBusy] = useState(false);
  const phone = usePhone();
  const sendRef = useRef<HTMLSpanElement>(null);
  const fileRef = useRef<HTMLSpanElement>(null);
  useDismiss(sendRef, open === "send", () => setOpen(null));
  useDismiss(fileRef, open === "file", () => setOpen(null));
  useEffect(() => removePrintFrame, []);

  const report = () => buildDailyReport({ date, user, ...parseJournal(journal) });

  async function run(task: () => Promise<void>) {
    setOpen(null);
    setBusy(true);
    try {
      await task();
    } catch {
      // 文は onDiscord などが出す
    } finally {
      setBusy(false);
    }
  }

  const toggle = (which: "send" | "file") => setOpen((o) => (o === which ? null : which));

  const sendDiscord = () => void run(() => onDiscord(report()));
  const sendMail = () =>
    void run(async () => {
      // メールのアプリが起動していないと、開くまでに時間がかかる・何も出ないことがあるので、貼れるようにコピーもしておく（7-29）
      const copied = await copyText(report()).then(() => true, () => false);
      onStatus(copied ? tr("メールのアプリを開いています（日報の文はコピーしました）") : tr("メールのアプリを開いています"));
      try {
        await openUrl(mailtoUrl(report()));
      } catch (e) {
        onStatus(tr("メールのアプリを開けませんでした: {e}", { e: String(e) }));
      }
    });
  const copyReport = () =>
    void run(async () => {
      try {
        await copyText(report());
        onStatus(tr("日報をコピーしました"));
      } catch (e) {
        onStatus(tr("コピーできませんでした: {e}", { e: String(e) }));
      }
    });
  const saveMarkdown = () => void run(() => onSaveMarkdown(date, journal));
  const printPdf = () => void run(async () => printHtml(journalHtml(journal, date)));

  if (phone) {
    return (
      <>
        <div className="ph-li">
          <span className="ph-li-icon" aria-hidden="true">📤</span>
          <button type="button" className="ph-li-main" disabled={busy} onClick={() => setOpen("sheet")}>{tr("日報を送る・ファイルで出す")}</button>
        </div>
        <MobileSheet open={open === "sheet"} title={tr("日報")} onClose={() => setOpen(null)}>
          <SheetOption icon="💬" onClick={sendDiscord}>{tr("Discord に送る")}</SheetOption>
          <SheetOption icon="✉️" onClick={sendMail}>{tr("メールで送る")}</SheetOption>
          <SheetOption icon="📋" onClick={copyReport}>{tr("コピーする")}</SheetOption>
          <div className="m-sheet-line" />
          <SheetOption icon="💾" onClick={saveMarkdown}>{tr("Markdown（.md）")}</SheetOption>
          <SheetOption icon="💾" onClick={printPdf}>PDF</SheetOption>
        </MobileSheet>
      </>
    );
  }

  return (
    <>
      <span className="close-menu" ref={sendRef}>
        <button type="button" className="btn-sm" disabled={busy} aria-expanded={open === "send"} onClick={() => toggle("send")}>
          {tr("📤 日報を送る ▾")}
        </button>
        {open === "send" && (
          <div className="close-menu-pop jv-share-pop" role="menu">
            <button type="button" role="menuitem" onClick={sendDiscord}>
              {tr("💬 Discord に送る")}
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={sendMail}
            >
              {tr("✉️ メールで送る")}
            </button>
            <button
              type="button"
              role="menuitem"
              title={tr("Teams などに貼る")}
              onClick={copyReport}
            >
              {tr("📋 コピーする")}
            </button>
          </div>
        )}
      </span>
      <span className="close-menu" ref={fileRef}>
        <button type="button" className="btn-sm" disabled={busy} aria-expanded={open === "file"} onClick={() => toggle("file")}>
          {tr("💾 ファイルで出す ▾")}
        </button>
        {open === "file" && (
          <div className="close-menu-pop jv-share-pop" role="menu">
            <button type="button" role="menuitem" onClick={saveMarkdown}>
              {tr("Markdown（.md）")}
            </button>
            <button type="button" role="menuitem" title={tr("印刷の窓で「PDF に保存」を選ぶ")} onClick={printPdf}>
              PDF
            </button>
          </div>
        )}
      </span>
    </>
  );
}
