import { useEffect, useState, type ReactNode } from "react";
import { celebrateDone } from "../../lib/celebrate";
import { notifyPullMerged } from "../../lib/eventNotice";
import {
  deletePullBranch,
  mergePull,
  restorePullBranch,
  setPullDraft,
  updatePull,
  updatePullBranch,
  type MergeMethod,
  type PullDetail,
  type PullRepoInfo,
} from "../../lib/pulls";
import type { CommitChecks } from "../../lib/actions";
import { tr, trx } from "../../lib/i18n";

const METHOD_KEY = "pull-merge-method";

export interface PullMergeArgs {
  owner: string;
  repo: string;
  pull: PullDetail;
  info: PullRepoInfo | null;
  currentUser: string;
  /** マージすると閉じる Issue（入れる先が既定のブランチのときだけ） */
  closes: number[];
  /** 読み直す（詳細と一覧） */
  onChanged: () => void;
  /** マージした（Closes で閉じる Issue の番号。読み直して、状態のラベルを外す） */
  onMerged?: (closes: number[]) => void;
  /** ブランチの先頭のコミットのチェック（読めないときは null） */
  checks: CommitChecks | null;
}

function loadMethod(): MergeMethod {
  try {
    const v = localStorage.getItem(METHOD_KEY);
    return v === "squash" || v === "rebase" ? v : "merge";
  } catch {
    return "merge";
  }
}

/** 開いているプルリクが、今マージできるか */
function mergeState(pull: PullDetail): { icon: string; tone: string; title: string; text: ReactNode; checking: boolean; conflict: boolean } {
  const state = pull.mergeable_state;
  const checking = pull.mergeable === null || state === "unknown";
  const conflict = state === "dirty" || pull.mergeable === false;

  let status: { icon: string; tone: string; title: string; text: ReactNode };
  if (pull.draft) {
    status = { icon: "📝", tone: "draft", title: tr("下書きです"), text: tr("下書きのあいだはマージできません。") };
  } else if (checking) {
    status = { icon: "⏳", tone: "wait", title: tr("マージできるか GitHub が調べています…"), text: tr("少し待つと表示されます。") };
  } else if (conflict) {
    status = {
      icon: "⚠",
      tone: "bad",
      title: tr("競合（コンフリクト）があります"),
      text: (
        <>
          {trx("<0>{base}</0> でも同じところが変わっています。この PC で <1>{base}</1> を <2>{head}</2> に取り込みます。競合を直してコミットとプッシュをすると、マージできるようになります（<3>git switch {head}</3> → <4>git pull</4> → <5>git merge origin/{base}</5> → 直す → コミット → プッシュ）。", { base: pull.base, head: pull.head }, [<code />, <code />, <code />, <code />, <code />, <code />])}
        </>
      ),
    };
  } else if (state === "behind") {
    status = {
      icon: "↻",
      tone: "warn",
      title: tr("{base} に新しいコミットがあります", { base: pull.base }),
      text: <>{tr("先に取り込んで（ブランチを更新して）から、マージします。")}</>,
    };
  } else if (state === "blocked") {
    status = {
      icon: "🔒",
      tone: "warn",
      title: tr("まだマージできません"),
      text: tr("ブランチの保護ルールで、承認や、チェックの成功が必要です。"),
    };
  } else if (state === "unstable") {
    status = { icon: "⚠", tone: "warn", title: tr("失敗したチェックがあります"), text: tr("マージはできますが、先に確かめておきましょう。") };
  } else {
    status = { icon: "✔", tone: "ok", title: tr("マージできます"), text: tr("競合はありません。") };
  }
  return { ...status, checking, conflict };
}

/** マージ・閉じる・ブランチの片づけの処理（PC の MergeBox と、スマホの PhonePull で使う） */
export function usePullMerge({ owner, repo, pull, info, currentUser, closes, onChanged, onMerged, checks }: PullMergeArgs) {
  const [method, setMethodState] = useState<MergeMethod>(loadMethod);
  // 「マージしたら GitHub のブランチを消す」は、どのブランチでも、はじめは外しておく（消したいときだけ入れる。#296）
  const [deleteBranch, setDeleteBranch] = useState(false);
  const [confirming, setConfirming] = useState<"merge" | "close" | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    setConfirming(null);
    setError(null);
    setNote(null);
    setDeleteBranch(false);
  }, [pull.number]);

  const allowed: MergeMethod[] = info
    ? (["merge", "squash", "rebase"] as MergeMethod[]).filter((m) =>
        m === "merge" ? info.allow_merge_commit : m === "squash" ? info.allow_squash_merge : info.allow_rebase_merge,
      )
    : ["merge", "squash", "rebase"];
  const chosen = allowed.includes(method) ? method : allowed[0] ?? "merge";
  const author = pull.user?.login ?? "";
  const mine = author !== "" && author === currentUser;
  const canPush = info?.can_push ?? false;
  const canDeleteBranch = pull.same_repo && pull.head !== info?.default_branch;

  function setMethod(m: MergeMethod) {
    setMethodState(m);
    try {
      localStorage.setItem(METHOD_KEY, m);
    } catch {
      // 覚えられなくても、今は選べる
    }
  }

  /** できたら true（スマホは、できたら板を閉じる） */
  async function run(label: string, task: () => Promise<void>): Promise<boolean> {
    setBusy(label);
    setError(null);
    setNote(null);
    try {
      await task();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(null);
      setConfirming(null);
    }
  }

  const merge = (button: HTMLElement) =>
    run(tr("マージしています…"), async () => {
      const autoDelete = info?.delete_branch_on_merge ?? false;
      const result = await mergePull(owner, repo, pull.number, chosen, pull.head_sha, canDeleteBranch && deleteBranch && !autoDelete ? pull.head : null);
      const also = closes.length > 0 ? tr("（{join} も閉じました）", { join: closes.map((n) => `#${n}`).join(tr("・")) }) : "";
      celebrateDone(`#${pull.number}`, button, tr("#{number} をマージしました{also}", { number: pull.number, also }));
      notifyPullMerged(owner, repo, pull, closes);
      if (result.branch_error) setNote(tr("マージしました。{branch_error}", { branch_error: result.branch_error }));
      onChanged();
      onMerged?.(closes);
    });

  const status = mergeState(pull);
  const FAILED = ["failure", "timed_out", "action_required", "startup_failure"];
  const failedChecks = checks
    ? [
        ...checks.checks.filter((c) => c.status === "completed" && FAILED.includes(c.conclusion ?? "")).map((c) => ({ name: c.name, url: c.details_url, fallback: c.html_url })),
        ...checks.statuses.filter((s) => s.state === "failure" || s.state === "error").map((s) => ({ name: s.context, url: s.target_url, fallback: s.target_url })),
      ]
    : [];
  const pendingChecks = checks ? checks.checks.filter((c) => c.status !== "completed").length + checks.statuses.filter((s) => s.state === "pending").length : 0;

  return {
    allowed,
    method: chosen,
    setMethod,
    canPush,
    mine,
    canDeleteBranch,
    autoDelete: info?.delete_branch_on_merge ?? false,
    deleteBranch,
    setDeleteBranch,
    confirming,
    setConfirming,
    busy,
    error,
    note,
    status,
    /** 今はマージできない（下書き・調べている・競合） */
    blocked: pull.draft || status.checking || status.conflict,
    failedChecks,
    pendingChecks,
    merge,
    removeBranch: () => run(tr("消しています…"), async () => { await deletePullBranch(owner, repo, pull.head); onChanged(); }),
    restoreBranch: () => run(tr("戻しています…"), async () => { await restorePullBranch(owner, repo, pull.head, pull.head_sha); onChanged(); }),
    reopen: () => run(tr("開き直しています…"), async () => { await updatePull(owner, repo, pull.number, { pullState: "open" }); onChanged(); }),
    close: () => run(tr("閉じています…"), async () => { await updatePull(owner, repo, pull.number, { pullState: "closed" }); onChanged(); }),
    ready: () => run(tr("切り替えています…"), async () => { await setPullDraft(pull.node_id, false); onChanged(); }),
    updateBranch: () => run(tr("更新しています…"), async () => { await updatePullBranch(owner, repo, pull.number, pull.head_sha); setNote(tr("ブランチを更新しています")); window.setTimeout(onChanged, 2500); }),
  };
}

export type PullMerge = ReturnType<typeof usePullMerge>;
