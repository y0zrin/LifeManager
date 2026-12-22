// GitHub へ移す（L-11・4-9 #163。画面案 ⑧）。設定 → 接続 の「このプロジェクト（この PC だけ）」から開く。
// ログイン → リポジトリ（作品のフォルダを上げる。PublishDialog）→ 移すものの数 → 進み（migrate-progress）→ GitHub のプロジェクトとして開く。
// 止まっても、もう一度移すと続きから（同じタスクを二重に作らない。Rust の local::migrate）
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";
import { checkToken, type TokenReport } from "../../lib/auth";
import { isEscape } from "../../lib/keys";
import { MIGRATE_STEPS, migratePlan, migrateToGitHub, type MigrateInfo, type MigrateProgress, type MigrateStep } from "../../lib/project";
import { GitHubLogin } from "./GitHubLogin";
import { PublishDialog } from "./PublishDialog";
import { listSep, tr } from "../../lib/i18n";

type Stage = "login" | "repo" | "confirm" | "run" | "done";

const STEP_NAMES: Record<MigrateStep, string> = {
  labels: tr("ラベル"),
  milestones: tr("マイルストーン"),
  tasks: tr("タスク（コメントと日時もいっしょに）"),
  numbers: tr("番号を直す（本文・コメントの #番号）"),
  links: tr("親子と閉じ方"),
  files: tr("日誌と設定"),
};

const isStep = (s: string): s is MigrateStep => (MIGRATE_STEPS as readonly string[]).includes(s);

/** 画面の切り替えの動き（transform）の内側だと、重ねる画面がずれるので、アプリのいちばん外側に出す */
const onTop = (node: ReactNode) => createPortal(node, document.querySelector("main.app") ?? document.body);

interface MigrateDialogProps {
  /** ローカルのプロジェクトの名前 */
  name: string;
  /** 移し終えた: GitHub のプロジェクトとして開く（root は作品のフォルダ。作業フォルダにする） */
  onOpen: (owner: string, repo: string, root: string) => Promise<void>;
  /** 移し終えた（開かずに閉じても、一覧に GitHub のプロジェクトと「移した」の印が出るよう、一覧を読み直す） */
  onMigrated?: () => void;
  onClose: () => void;
}

export function MigrateDialog({ name, onOpen, onMigrated, onClose }: MigrateDialogProps) {
  const [me, setMe] = useState<TokenReport | null>(null);
  const [info, setInfo] = useState<MigrateInfo | null>(null);
  const [stage, setStage] = useState<Stage | null>(null);
  const [target, setTarget] = useState<{ owner: string; repo: string } | null>(null);
  const [resumed, setResumed] = useState(false);
  const [done, setDone] = useState<MigrateStep[]>([]);
  const [current, setCurrent] = useState<MigrateProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sent, setSent] = useState(0);
  const [kept, setKept] = useState<string[]>([]);

  // はじめ: ログインしているか・移すものの数・前に移しかけた先（あれば、そこへ続きから）
  useEffect(() => {
    let alive = true;
    Promise.all([checkToken({ repos: [] }).catch(() => null), migratePlan(name)])
      .then(([report, plan]) => {
        if (!alive) return;
        setMe(report);
        setInfo(plan);
        const resume = plan.progress && !plan.progress.finished ? plan.progress : null;
        if (resume) {
          setTarget({ owner: resume.owner, repo: resume.repo });
          setDone(resume.done.filter(isStep));
          setResumed(true);
        }
        setStage(!report ? "login" : resume ? "confirm" : "repo");
      })
      .catch((e) => alive && setError(String(e)));
    return () => {
      alive = false;
    };
  }, [name]);

  // 段ごとの進み。今の段より前は済んだ
  useEffect(() => {
    let off: (() => void) | undefined;
    let disposed = false;
    listen<MigrateProgress>("migrate-progress", (e) => {
      const p = e.payload;
      setCurrent(p);
      const before = MIGRATE_STEPS.slice(0, MIGRATE_STEPS.indexOf(p.step));
      setDone((d) => [...new Set([...d, ...before])]);
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else off = unlisten;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      off?.();
    };
  }, []);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (isEscape(e) && !busy && stage !== "repo") onClose();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [busy, stage, onClose]);

  async function loggedIn() {
    const report = await checkToken({ repos: [] }).catch(() => null);
    setMe(report);
    if (report) setStage(target ? "confirm" : "repo");
  }

  async function start() {
    if (!target) return;
    setStage("run");
    setBusy(true);
    setError(null);
    try {
      const result = await migrateToGitHub(name, target.owner, target.repo);
      setDone([...MIGRATE_STEPS]);
      setCurrent(null);
      setSent(result.tasks);
      setKept(result.kept ?? []);
      setStage("done");
      onMigrated?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function open() {
    if (!target || !info) return;
    setBusy(true);
    setError(null);
    try {
      await onOpen(target.owner, target.repo, info.root);
      onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  // リポジトリを用意して、作品のフォルダを上げる（手元のフォルダを GitHub に上げる、と同じ画面）
  if (stage === "repo" && me && info) {
    return onTop(
      <PublishDialog
        purpose="migrate"
        login={me.login}
        initialFolder={info.root}
        onBack={onClose}
        onDone={async (owner, repo) => {
          setTarget({ owner, repo });
          setStage("confirm");
        }}
      />,
    );
  }

  const where = target ? `${target.owner}/${target.repo}` : "";
  const steps = (
    <ol className="migrate-steps">
      <li className="done">{tr("ログイン")}</li>
      <li className="done">{tr("リポジトリ（作品のフォルダを上げた）")}</li>
      {MIGRATE_STEPS.map((s) => {
        const isDone = done.includes(s);
        const isOn = !isDone && current?.step === s;
        return (
          <li key={s} className={isDone ? "done" : isOn ? "on" : ""}>
            {STEP_NAMES[s]}
            {isOn && current.total > 0 && (
              <span className="migrate-count">
                {current.done} / {current.total}
              </span>
            )}
          </li>
        );
      })}
      <li className={stage === "done" ? "on" : ""}>{tr("GitHub のプロジェクトとして開く")}</li>
    </ol>
  );

  return onTop(
    <div className="palette-overlay git-dialog-back" onClick={() => !busy && onClose()}>
      <div className="git-dialog publish-dialog" role="dialog" aria-modal="true" aria-label={tr("GitHub へ移す")} onClick={(e) => e.stopPropagation()}>
        <h3>{tr("GitHub へ移す")}</h3>

        {stage === null && !error && (
          <p className="git-dialog-running">
            <i className="spinner" aria-hidden="true" /> {tr("読んでいます…")}
          </p>
        )}

        {stage === "login" && (
          <>
            <p className="git-dialog-message">{tr("GitHub でログインしていません")}</p>
            <GitHubLogin onDone={loggedIn} />
          </>
        )}

        {stage === "confirm" && info && (
          <>
            <dl className="setup-summary">
              <dt>{tr("移す先")}</dt>
              <dd>{where}</dd>
              <dt>{tr("タスク")}</dt>
              <dd>{info.plan.tasks}</dd>
              <dt>{tr("コメント")}</dt>
              <dd>{info.plan.comments}</dd>
              <dt>{tr("マイルストーン")}</dt>
              <dd>{info.plan.milestones}</dd>
              <dt>{tr("ラベル")}</dt>
              <dd>{info.plan.labels}</dd>
              <dt>{tr("日誌")}</dt>
              <dd>{info.plan.journals}</dd>
            </dl>
            {resumed && steps}
            <p className="git-dialog-note">{tr("GitHub に作った Issue は、Life Manager からは消せません。この PC のデータは消しません")}</p>
          </>
        )}

        {(stage === "run" || stage === "done") && (
          <>
            <p className="git-dialog-message">{tr("移す先: {where}", { where })}</p>
            {steps}
          </>
        )}

        {stage === "done" && <p className="local-folder-message local-folder-message--ok">{tr("✔ タスクを {sent} 件移しました", { sent })}</p>}
        {stage === "done" && kept.length > 0 && <p className="git-dialog-note">{tr("移した先にもうあったので、送らなかった設定: {files}", { files: kept.join(listSep()) })}</p>}
        {busy && stage === "run" && (
          <p className="git-dialog-running">
            <i className="spinner" aria-hidden="true" /> {tr("移しています…")}
          </p>
        )}
        {error && <p className="git-dialog-error">{error}</p>}

        <div className="git-dialog-actions add-project-actions">
          {!busy && stage !== "done" && (
            <button type="button" className="link-button" onClick={onClose}>
              {tr("← やめる")}
            </button>
          )}
          {stage === "confirm" && (
            <button type="button" className="btn-primary" onClick={start}>
              {resumed ? tr("続きから移す") : tr("移す")}
            </button>
          )}
          {stage === "run" && !busy && error && (
            <button type="button" className="btn-primary" title={tr("止まったところから続けます。同じタスクは二重に作りません")} onClick={start}>
              {tr("もう一度")}
            </button>
          )}
          {stage === "done" && (
            <button type="button" className="btn-primary" disabled={busy} onClick={open}>
              {tr("GitHub のプロジェクトとして開く")}
            </button>
          )}
        </div>
      </div>
    </div>,
  );
}
