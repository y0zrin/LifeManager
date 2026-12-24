// スマホ: リポジトリを切り替えるパネル。行を押すと切り替え、「⋯」で GitHub で開く・一覧から外す
import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Project } from "../../lib/types";
import { isLocalProject } from "../../lib/project";
import { repoKey } from "../../hooks/useRepoFolderActions";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { tr } from "../../lib/i18n";

interface RepoSheetProps {
  open: boolean;
  onClose: () => void;
  projects: Project[];
  owner: string;
  repo: string;
  onSwitch: (owner: string, repo: string) => void | Promise<void>;
  onRemove: (owner: string, repo: string) => Promise<void>;
  onAdd: () => void;
}

export function RepoSheet({ open, onClose, projects, owner, repo, onSwitch, onRemove, onAdd }: RepoSheetProps) {
  const [more, setMore] = useState<Project | null>(null);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const current = `${owner}/${repo}`;
  const nameOf = (p: Project) => p.name || repoKey(p);

  function closeMore() {
    setMore(null);
    setAsking(false);
    setError(null);
  }

  async function remove(p: Project) {
    try {
      await onRemove(p.owner, p.repo);
      closeMore();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <>
      <MobileSheet open={open} title={tr("リポジトリ")} onClose={onClose}>
        {projects.map((p) => {
          const k = repoKey(p);
          return (
            <div key={k} className="m-opt-row">
              <SheetOption icon={isLocalProject(p.owner) ? "📁" : "📦"} on={k === current} note={p.name && p.name !== k && !isLocalProject(p.owner) ? k : undefined}
                onClick={() => {
                  onClose();
                  if (k !== current) void onSwitch(p.owner, p.repo);
                }}>
                {nameOf(p)}
              </SheetOption>
              <button type="button" className="m-opt-more" aria-label={tr("{k} の操作", { k: nameOf(p) })} onClick={() => setMore(p)}>⋯</button>
            </div>
          );
        })}
        <div className="m-sheet-line" />
        <SheetOption icon="＋" onClick={() => { onClose(); onAdd(); }}>{tr("リポジトリを追加")}</SheetOption>
      </MobileSheet>
      <MobileSheet open={more !== null} title={more ? nameOf(more) : ""} onClose={closeMore}>
        {more && !isLocalProject(more.owner) && (
          <SheetOption icon="🌐" onClick={() => { openUrl(`https://github.com/${repoKey(more)}`).catch(() => {}); closeMore(); }}>{tr("GitHub で開く")}</SheetOption>
        )}
        {more && repoKey(more) === current ? (
          <p className="m-note">{tr("今のリポジトリは一覧から外せません（ほかに切り替えてから）")}</p>
        ) : more && asking ? (
          <div className="m-form">
            <p className="m-text">{tr("一覧から外しますか？（GitHub のリポジトリやフォルダは消えません）")}</p>
            <div className="m-form-row">
              <button type="button" className="m-sub" onClick={() => setAsking(false)}>{tr("やめる")}</button>
              <button type="button" className="m-go" onClick={() => void remove(more)}>{tr("外す")}</button>
            </div>
          </div>
        ) : (
          <SheetOption icon="➖" onClick={() => setAsking(true)}>{tr("一覧から外す")}</SheetOption>
        )}
        {error && <p className="m-note err">{error}</p>}
      </MobileSheet>
    </>
  );
}
