import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "../../lib/invoke";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { baseName, extOf, formatBytes, KIND_GROUPS, KIND_ICONS, KIND_LABELS, kindOf, readMediaBytes, type MediaFile } from "../../lib/media";
import { useBlobUrl } from "../../hooks/useBlobUrl";
import { LANG_NAMES } from "../../lib/highlight";
import { isEscape } from "../../lib/keys";
import { usePortalHost } from "../../hooks/usePortalHost";
import { usePhone } from "../../hooks/usePhone";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { PhoneBtn } from "../phone/PhoneBar";
import { MvToolsSlot } from "./MvTools";
import { ImageView } from "./ImageView";
import { AudioView } from "./AudioView";
import { ModelView } from "./ModelView";
import { CodeView, CsvView, HtmlView, MarkdownView } from "./TextViews";
import { tr } from "../../lib/i18n";

interface MediaViewerProps {
  files: MediaFile[];
  /** はじめに開くファイル（files の中の番号） */
  start: number;
  /** 一覧の見出し（「#11 の成果物」など） */
  title?: string;
  onClose: () => void;
  /** そのファイルの、そのコミットでの差分（コードの「このコミットの変更」）。なければ出さない */
  loadPatch?: (file: MediaFile) => Promise<string | null>;
  /** コードは、はじめから「このコミットの変更」を出す（スマホの、コミットの内容から開いた時） */
  patchFirst?: boolean;
}

type Loaded = { bytes?: ArrayBuffer; error?: string };

const keyOf = (f: MediaFile) => `${f.source.kind === "local" ? "local" : f.source.sha}|${f.path}`;

/** 読んだ中身を覚えておく上限（1 つは 200 MB まで読める。多く・大きく読むと、前に見たものから忘れる。忘れたものは、また見るときに読み直す） */
const KEEP_BYTES = 256 * 1024 * 1024;
const KEEP_FILES = 30;

/** 上限に収める: 見た順（recent。新しい順）に残し、あふれたものを忘れる。今見ているもの（current）は忘れない */
function trimLoaded(m: Record<string, Loaded>, recent: string[], current: string): Record<string, Loaded> {
  const out: Record<string, Loaded> = {};
  let bytes = 0;
  let count = 0;
  for (const k of [current, ...recent.filter((r) => r !== current)]) {
    const v = m[k];
    if (!v) continue;
    const size = v.bytes?.byteLength ?? 0;
    if (k !== current && (count >= KEEP_FILES || bytes + size > KEEP_BYTES)) continue;
    out[k] = v;
    bytes += size;
    count++;
  }
  return out;
}

/** 作業フォルダの中のファイルの場所（Windows の区切り） */
function joinPath(folder: string, file: string): string {
  return `${folder.replace(/[\\/]+$/, "")}\\${file.replace(/\//g, "\\")}`;
}

function VideoView({ bytes, path }: { bytes: ArrayBuffer; path: string }) {
  const url = useBlobUrl(bytes, path);
  return (
    <div className="mv-main full">
      <div className="mv-stage bg-dark mv-video-stage">
        {url && <video className="mv-video" src={url} controls loop />}
      </div>
    </div>
  );
}

function PdfView({ bytes, path }: { bytes: ArrayBuffer; path: string }) {
  const url = useBlobUrl(bytes, path);
  return (
    <div className="mv-main full">
      {url && <iframe className="mv-pdf" title="PDF" src={url} />}
    </div>
  );
}

/**
 * メディアビューワー（成果物・コミットのファイル・作業フォルダのファイルを、アプリの中で見る）。
 * 左に一覧（種類ごと。← → で次のファイル）、右に中身: 画像（スプライトシートの再生）・音・動画・3D・コード・テキスト・表・HTML・PDF。
 * 中身は、この PC の作業フォルダ・この PC の git・GitHub の順に読む
 */
export function MediaViewer({ files, start, title, onClose, loadPatch, patchFirst }: MediaViewerProps) {
  const host = usePortalHost();
  const phone = usePhone();
  // スマホ: 見せ方のボタンを出す所と、ファイルを選ぶパネル
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  const [picking, setPicking] = useState(false);
  const [index, setIndex] = useState(() => Math.max(0, Math.min(start, files.length - 1)));
  // 外のアプリ・ブラウザで開けなかったわけ（ファイルを移ると消す）
  const [outsideNote, setOutsideNote] = useState<string | null>(null);
  useEffect(() => setOutsideNote(null), [index]);
  /** 作業フォルダのファイルを、外のアプリ（HTML はブラウザ）で開く。開いてよい種類だけ（アプリの Rust 側で確かめる） */
  const openOutside = (p: string) => {
    if (!folder) return;
    setOutsideNote(null);
    invoke("media_open_local", { path: folder, file: p }).catch((e) => setOutsideNote(String(e)));
  };
  const [loaded, setLoaded] = useState<Record<string, Loaded>>({});
  const [info, setInfo] = useState<Record<string, string>>({});
  const file = files[index];
  const key = file ? keyOf(file) : "";
  const kind = file ? kindOf(file.path) : "other";
  const removed = file?.status === "removed";

  // 一覧の並び（種類ごと）。← → はこの並びで動く
  const order = useMemo(() => {
    const out: number[] = [];
    for (const g of KIND_GROUPS) files.forEach((f, i) => g.kinds.includes(kindOf(f.path)) && out.push(i));
    return out;
  }, [files]);

  // 見た順（新しい順。覚えておく上限を超えたら、古く見たものから忘れる）
  const recent = useRef<string[]>([]);
  const loadedNow = useRef(loaded);
  loadedNow.current = loaded;
  useEffect(() => {
    if (!file || removed) return;
    recent.current = [key, ...recent.current.filter((k) => k !== key)];
    if (loadedNow.current[key]) return;
    let alive = true;
    const put = (v: Loaded) => alive && setLoaded((m) => trimLoaded({ ...m, [key]: v }, recent.current, key));
    readMediaBytes(file)
      .then((bytes) => put({ bytes }))
      .catch((e) => put({ error: String(e) }));
    return () => {
      alive = false;
    };
  }, [file, key, removed]);

  const move = useCallback(
    (step: number) => {
      const at = order.indexOf(index);
      const next = order[(at + step + order.length) % order.length];
      if (next !== undefined) setIndex(next);
    },
    [order, index],
  );

  // ← → で次のファイル・Esc で閉じる（下の画面には渡さない）
  useEffect(() => {
    // ファイルを選ぶパネルが開いている時の Esc は、パネルが閉じる
    if (picking) return;
    function onKey(e: KeyboardEvent) {
      const t = e.target as HTMLElement | null;
      // スマホの戻るボタンの Esc は document に来る（closest がない）
      const typing = !!t?.closest?.("input, textarea, select, [contenteditable='true']");
      if (isEscape(e)) {
        e.stopPropagation();
        e.preventDefault();
        onClose();
      } else if (!typing && (e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.ctrlKey && !e.altKey) {
        e.stopPropagation();
        e.preventDefault();
        move(e.key === "ArrowRight" ? 1 : -1);
      }
    }
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [move, onClose, picking]);

  const setFileInfo = useCallback((text: string) => setInfo((m) => (m[key] === text ? m : { ...m, [key]: text })), [key]);
  const folder = file?.source.folder;
  const patchLoader = useMemo(() => (file && loadPatch && file.source.kind === "commit" ? () => loadPatch(file) : undefined), [file, loadPatch]);

  if (!host || !file) return null;
  const now = loaded[key];
  const ext = extOf(file.path);
  const dir = file.path.includes("/") ? file.path.slice(0, file.path.lastIndexOf("/") + 1) : "";

  let content;
  if (removed) {
    content = <div className="mv-main full"><p className="mv-note center">{tr("このコミットで消えたファイルです")}</p></div>;
  } else if (!now) {
    content = <div className="mv-main full"><p className="mv-note center"><i className="spinner" aria-hidden="true" /> {" "}{tr("読み込んでいます…")}</p></div>;
  } else if (now.error) {
    content = <div className="mv-main full"><p className="mv-note center error">{now.error.replace(/^git [^\n]*\n/, "")}</p></div>;
  } else if (now.bytes) {
    const b = now.bytes;
    const p = file.path;
    content =
      kind === "image" ? <ImageView key={key} bytes={b} path={p} onInfo={setFileInfo} />
      : kind === "audio" ? <AudioView key={key} bytes={b} path={p} onInfo={setFileInfo} />
      : kind === "video" ? <VideoView key={key} bytes={b} path={p} />
      : kind === "model" ? <ModelView key={key} bytes={b} path={p} onInfo={setFileInfo} />
      : kind === "markdown" ? <MarkdownView key={key} bytes={b} />
      : kind === "csv" ? <CsvView key={key} bytes={b} path={p} onInfo={setFileInfo} />
      : kind === "html" ? <HtmlView key={key} bytes={b} onOpenOutside={folder ? () => openOutside(p) : undefined} />
      : kind === "pdf" ? <PdfView key={key} bytes={b} path={p} />
      : kind === "code" || kind === "text" ? <CodeView key={key} bytes={b} path={p} loadPatch={patchLoader} patchFirst={patchFirst} onInfo={setFileInfo} />
      : (
        <div className="mv-main full">
          <div className="mv-note center">
            {tr("この形式（.{ext}）はここでは見られません。", { ext: ext || "?" })}
            {folder && <div className="mv-row center"><button type="button" className="btn-sm" onClick={() => openOutside(p)}>{tr("外部のアプリで開く")}</button></div>}
          </div>
        </div>
      );
  }

  const label = kind === "code" ? LANG_NAMES[ext] ?? ext.toUpperCase() : `${KIND_LABELS[kind]}${ext ? ` ${ext.toUpperCase()}` : ""}`;

  const statusLabel = file.status && file.status !== "modified" && (file.status === "added" ? tr("足した") : file.status === "removed" ? tr("消した") : tr("名前を変えた"));
  // スマホ: 上はファイルの名前（見るだけ）、中は中身、下に見せ方・前後のファイル・閉じる
  if (phone) {
    const at = order.indexOf(index);
    return createPortal(
      <MvToolsSlot.Provider value={slot}>
        <div className="mv-back">
          <div className="mv" role="dialog" aria-modal="true" aria-label={tr("{baseName} を見る", { baseName: baseName(file.path) })}>
            <div className="mv-head">
              <span className="mv-icon" aria-hidden="true">{KIND_ICONS[kind]}</span>
              <span className="mv-path">
                <b>{baseName(file.path)}</b>
                <small>{[statusLabel, info[key] || (now?.bytes && formatBytes(now.bytes.byteLength)), dir].filter(Boolean).join("　")}</small>
              </span>
            </div>
            <div className="mv-body">{content}</div>
            <div className="mv-foot">
              <div className="mv-tools" ref={setSlot} />
              <div className="phone-row">
                {files.length > 1 && (
                  <>
                    <PhoneBtn size="icon" aria-label={tr("前のファイル")} onClick={() => move(-1)}>‹</PhoneBtn>
                    <PhoneBtn size="wide" onClick={() => setPicking(true)}>
                      <span className="phone-btn-text">{baseName(file.path)}</span> <span className="ph-at">{at + 1}/{order.length} ▴</span>
                    </PhoneBtn>
                    <PhoneBtn size="icon" aria-label={tr("次のファイル")} onClick={() => move(1)}>›</PhoneBtn>
                  </>
                )}
                <PhoneBtn size={files.length > 1 ? "icon" : "wide"} aria-label={tr("閉じる")} onClick={onClose}>{files.length > 1 ? "×" : tr("閉じる")}</PhoneBtn>
              </div>
            </div>
          </div>
        </div>
        <MobileSheet open={picking} title={title ?? tr("ファイル")} onClose={() => setPicking(false)}>
          {order.map((i) => {
            const f = files[i];
            return (
              <SheetOption key={keyOf(f)} icon={KIND_ICONS[kindOf(f.path)]} on={i === index} onClick={() => { setPicking(false); setIndex(i); }}
                note={[f.status === "removed" ? tr("消した") : f.additions || f.deletions ? `+${f.additions ?? 0} −${f.deletions ?? 0}` : KIND_LABELS[kindOf(f.path)], f.path.includes("/") ? f.path.slice(0, f.path.lastIndexOf("/") + 1) : ""].filter(Boolean).join("　")}>
                {baseName(f.path)}
              </SheetOption>
            );
          })}
        </MobileSheet>
      </MvToolsSlot.Provider>,
      host,
    );
  }

  return createPortal(
    <div className="mv-back" onClick={onClose}>
      <div className="mv" role="dialog" aria-modal="true" aria-label={tr("{baseName} を見る", { baseName: baseName(file.path) })} onClick={(e) => e.stopPropagation()}>
        <div className="mv-head">
          <span className="mv-icon" aria-hidden="true">{KIND_ICONS[kind]}</span>
          <span className="mv-path">
            <b>{baseName(file.path)}</b>
            {dir && <small>{dir}</small>}
          </span>
          <span className="mv-badge k">{label}</span>
          {(info[key] || now?.bytes) && <span className="mv-badge">{[info[key], now?.bytes ? formatBytes(now.bytes.byteLength) : ""].filter(Boolean).join(tr(" ・ "))}</span>}
          {statusLabel && <span className={`mv-badge st-${file.status}`}>{statusLabel}</span>}
          <span className="grow" />
          {file.commitLabel && <span className="mv-commit" title={file.commitLabel}>{file.commitLabel}</span>}
          {folder && (
            <button type="button" className="btn-sm" onClick={() => void revealItemInDir(joinPath(folder, file.path)).catch(() => {})}
              title={file.source.kind === "commit" ? tr("作業フォルダの今のファイルをエクスプローラーで表示します") : undefined}>
              {tr("🗂 エクスプローラーで表示")}
            </button>
          )}
          <button type="button" className="mv-close" onClick={onClose} aria-label={tr("閉じる")} title={tr("閉じる（Esc）")}>×</button>
        </div>
        {outsideNote && <p className="mv-note error mv-outside-note" role="alert">{outsideNote}</p>}
        <div className="mv-body">
          <nav className="mv-list" aria-label={tr("ファイル")}>
            {title && <div className="mv-list-title">{title}</div>}
            {KIND_GROUPS.map((g) => {
              const items = files.map((f, i) => ({ f, i })).filter(({ f }) => g.kinds.includes(kindOf(f.path)));
              if (!items.length) return null;
              return (
                <div key={g.label}>
                  <div className="mv-list-h">{g.label} {items.length}</div>
                  {items.map(({ f, i }) => (
                    <button key={keyOf(f)} type="button" className={`mv-item${i === index ? " on" : ""}${f.status === "removed" ? " removed" : ""}`}
                      onClick={() => setIndex(i)} title={f.path}>
                      <span className="mv-item-ic" aria-hidden="true">{KIND_ICONS[kindOf(f.path)]}</span>
                      <span className="mv-item-name">
                        {baseName(f.path)}
                        <small>
                          {f.status === "removed" ? tr("消した") : f.additions != null && f.deletions != null && (f.additions > 0 || f.deletions > 0) ? `+${f.additions} −${f.deletions}` : KIND_LABELS[kindOf(f.path)]}
                        </small>
                      </span>
                    </button>
                  ))}
                </div>
              );
            })}
          </nav>
          {content}
        </div>
      </div>
    </div>,
    host,
  );
}
