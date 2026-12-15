import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { createLocal, localNameError, openLocal, probeLocal } from "../../lib/project";
import type { Project } from "../../lib/types";
import { tr } from "../../lib/i18n";

interface LocalSetupProps {
  /** 作った・開いた（プロジェクトの一覧の 1 件。もう一覧に入り、開くプロジェクトになっている） */
  onDone: (project: Project) => Promise<void> | void;
  onCancel: () => void;
}

type Stage = "folder" | "git";

const sep = (path: string) => (path.includes("\\") ? "\\" : "/");
const joinPath = (parent: string, name: string) => `${parent.replace(/[\\/]+$/, "")}${sep(parent)}${name}`;

/**
 * GitHub なしで使う（ローカルのプロジェクトを始める。1.1・L-01・4-2 #157）。PC だけ。
 * ① 作品のフォルダと名前（.lifemanager がもうあるフォルダなら、そのまま開く）→ ② git でなければ git init するか → できあがり（開く）。
 * セットアップのはじめの画面と、リポジトリを追加から使う
 */
export function LocalSetup({ onDone, onCancel }: LocalSetupProps) {
  const [stage, setStage] = useState<Stage>("folder");
  // 選んだフォルダ（もうあるもの）か、新しいフォルダを作る場所（parent。フォルダの名前はプロジェクトの名前）
  const [folder, setFolder] = useState("");
  const [parent, setParent] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [isGit, setIsGit] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const trimmed = name.trim();
  const root = parent !== null ? (trimmed ? joinPath(parent, trimmed) : "") : folder;
  const nameError = name === "" ? null : localNameError(name);

  async function run(work: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function chooseFolder() {
    const picked = await openDialog({ directory: true, title: tr("作品のフォルダを選ぶ") });
    if (typeof picked !== "string") return;
    await run(async () => {
      const probe = await probeLocal(picked);
      if (probe.exists) {
        // 別の PC からコピーしたときなど: 名前と git の段を飛ばして、続きから開く
        await onDone(await openLocal(probe.root));
        return;
      }
      setParent(null);
      setFolder(probe.root);
      setName(probe.name);
      setIsGit(probe.is_git);
    });
  }

  async function chooseParent() {
    const picked = await openDialog({ directory: true, title: tr("新しいフォルダを作る場所を選ぶ") });
    if (typeof picked !== "string") return;
    await run(async () => {
      const probe = await probeLocal(picked);
      if (probe.is_git) {
        // リポジトリの中に作ると、データのフォルダ（中に git がある）が作品の git に入ってしまう
        setError(tr("「{picked}」は git のリポジトリ（{root}）の中です。リポジトリの外を選ぶか、「参照…」でリポジトリのフォルダを選んでください", { picked, root: probe.root }));
        return;
      }
      setParent(picked);
      setFolder("");
      setIsGit(false);
    });
  }

  function create(gitInit: boolean) {
    void run(async () => onDone(await createLocal(root, trimmed, gitInit)));
  }

  const steps = [tr("フォルダ"), tr("名前"), "git", tr("できあがり")];
  const stepClass = (i: number) => {
    if (stage === "folder") return i <= 1 ? "on" : "";
    return i <= 1 ? "done" : i === 2 ? "on" : "";
  };

  return (
    <div className="local-setup">
      <ol className="setup-steps">
        {steps.map((s, i) => (
          <li key={s} className={stepClass(i)}>
            {i + 1}. {s}
            {stepClass(i) === "done" && " ✓"}
          </li>
        ))}
      </ol>

      {stage === "folder" && (
        <>
          <div className="local-setup-field">
            <span className="local-setup-label">{tr("作品のフォルダ")}</span>
            <div className="local-setup-folder">
              <code className={`local-setup-path${root ? "" : " empty"}`}
                title={tr("このフォルダの中に .lifemanager フォルダを作り、タスクや日誌を置きます。作品のファイルは変えません")}>
                {root || (parent !== null ? joinPath(parent, "…") : tr("まだ選んでいません"))}
              </code>
              <button type="button" className="btn-sm" disabled={busy} onClick={chooseFolder}
                title={tr(".lifemanager がもうあるフォルダなら、そのまま続きから開きます（別の PC へコピーしたときなど）")}>
                {tr("参照…")}
              </button>
              <button type="button" className="btn-sm" disabled={busy} onClick={chooseParent}
                title={tr("選んだ場所に、プロジェクトの名前でフォルダを作ります")}>
                {tr("新しいフォルダ…")}
              </button>
            </div>
          </div>
          <label className="local-setup-field">
            <span className="local-setup-label">{tr("プロジェクトの名前")}</span>
            <input className="input-full" value={name} maxLength={100} placeholder={tr("例: action-game")} disabled={busy}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.nativeEvent.isComposing && root && !nameError && !busy) {
                  if (isGit) create(false);
                  else setStage("git");
                }
              }} />
          </label>
          {nameError && <p className="token-error">{nameError}</p>}
          {error && <p className="token-error">{error}</p>}
          <div className="setup-actions">
            <button type="button" className="btn-sm" disabled={busy} onClick={onCancel}>{tr("← 戻る")}</button>
            <button type="button" className="btn-primary" disabled={!root || !trimmed || nameError !== null || busy}
              onClick={() => (isGit ? create(false) : setStage("git"))}>
              {busy ? tr("準備しています…") : isGit ? tr("はじめる") : tr("次へ")}
            </button>
          </div>
        </>
      )}

      {stage === "git" && (
        <>
          <p className="setup-lead"><b>{tr("このフォルダは、まだ git で記録されていません")}</b></p>
          <code className="local-setup-path" title={root}>{root}</code>
          <pre className="local-setup-command"><code>git init -b main</code></pre>
          {error && <p className="token-error">{error}</p>}
          <div className="setup-actions">
            <button type="button" className="btn-sm" disabled={busy} onClick={() => setStage("folder")}>{tr("← 戻る")}</button>
            <span className="local-setup-choices">
              <button type="button" className="btn-sm" disabled={busy} onClick={() => create(false)}
                title={tr("git init しなくても、タスク・ボード・ガント・日誌は使えます")}>
                {tr("あとで")}
              </button>
              <button type="button" className="btn-primary" disabled={busy} onClick={() => create(true)} autoFocus
                title={tr("git init すると、作品の変更をコミットで残せます（作業・ブランチ・全体図が使えるようになります）")}>
                {busy ? tr("準備しています…") : tr("git init する")}
              </button>
            </span>
          </div>
        </>
      )}
    </div>
  );
}
