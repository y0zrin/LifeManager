// 1 本のブランチのコミットを、日ごとの行に分ける（PC のブランチのページと、スマホのブランチの画面で使う）
import { appCommitKind, dayKey, longDay, type BranchEntry } from "./history";
import type { GitCommit, GitHistory } from "./types";
import { tr } from "./i18n";

/** 1 行に出すもの: コミット 1 つか、その日のアプリの自動コミットのまとめ */
export type CommitItem = { kind: "one"; commit: GitCommit } | { kind: "app"; commits: GitCommit[] };

export interface CommitDay {
  key: string;
  label: string;
  items: CommitItem[];
}

export interface CommitChip {
  kind: string;
  name: string;
}

/** コミットに付いているラベル（このブランチ自身は出さない。GitHub の控えは「GitHub の位置」として出す） */
export function commitChips(history: GitHistory, entry: BranchEntry, remoteProject: boolean): Map<string, CommitChip[]> {
  const map = new Map<string, CommitChip[]>();
  for (const r of history.refs) {
    if (r.kind === "branch" && r.name === entry.name) continue;
    if (r.kind === "remote" && (!remoteProject || r.name !== `origin/${entry.name}`)) continue;
    if (r.kind === "remote" && r.hash === entry.tip) continue;
    const chip = r.kind === "remote" ? { kind: "remote", name: tr("GitHub の位置") } : { kind: r.kind, name: r.name };
    map.set(r.hash, [...(map.get(r.hash) ?? []), chip]);
  }
  return map;
}

/** 日ごとに分け、アプリの自動コミットはその日のうちでまとめる（ラベルの付いているコミットは、まとめない） */
export function commitDays(chain: GitCommit[], chipsAt: Map<string, CommitChip[]>): CommitDay[] {
  const out: (CommitDay & { app: GitCommit[] | null })[] = [];
  for (const c of chain) {
    const key = dayKey(c.date);
    let day = out[out.length - 1];
    if (!day || day.key !== key) {
      day = { key, label: longDay(c.date), items: [], app: null };
      out.push(day);
    }
    if (appCommitKind(c.subject) && !chipsAt.has(c.hash)) {
      if (day.app) day.app.push(c);
      else {
        day.app = [c];
        day.items.push({ kind: "app", commits: day.app });
      }
    } else {
      day.items.push({ kind: "one", commit: c });
    }
  }
  return out;
}
