// Issue（開いている・閉じた）の読み込みと操作。コメント・サブイシュー（親子）・テンプレート・変更の履歴・見積もりも
import { noteReplied } from "../../lib/activity";
import { useState, useCallback, useEffect, useRef } from "react";
import { invoke } from "../../lib/invoke";
import { invokeWrite } from "../../lib/sending";
import { mergeIssueList } from "../../lib/issueMerge";
import { ESTIMATE_COLOR, UNITS, estimateLabel, withEstimate, type EstimateUnit } from "../../lib/estimate";
import type { CloseReason, GitHubComment, GitHubIssue, GitHubLabel, GitHubMilestone, TimelineEvent, TimelineResult, WriteFailure } from "../../lib/types";
import { isSending, issueRef, nextSendingNumber } from "../../lib/issueRef";
import { adjustSummary, isSameRepo, issueApiUrl, parseIssueApiUrl } from "../../lib/subIssues";
import type { IssueTemplate } from "../../lib/issueTemplates";
import { notifyEvent, type MakeEventNotice } from "../../lib/eventNotice";
import { isHelp, isHelpDone, parseHelp } from "../../lib/help";
import { mentioned } from "../../lib/nickname";
import { createdText, excerpt, helpText, newAssignees, statusText, todoText, updatedText } from "../../lib/noticeText";
import { isPending, PENDING_NOTE, type RepoScope } from "./shared";
import { isSectionLabel } from "../../lib/section";
import { hasUnlistedLabel, labelsApplied, labelsOnClose, labelsOnReopen, writeDenied } from "../../lib/labels";
import { tr } from "../../lib/i18n";

/** Issue の操作に要る、ほかのフックのもの */
interface IssueDeps {
  /** リポジトリのラベル（状態を変えたときなど、ラベルの色をそろえる） */
  labels: GitHubLabel[];
  /** マイルストーン（送っているあいだの仮の Issue にも、選んだマイルストーンを付けて出す） */
  milestones: GitHubMilestone[];
  loadLabels: () => Promise<void>;
  /** ログインしている人（自分に割り当てる・メモの担当） */
  currentUser: string;
  /** 操作と一緒に送る通知（イベント通知の設定による） */
  eventNotice: MakeEventNotice;
  /** 見積もりの単位（チームで一つ） */
  estimateUnit: EstimateUnit;
  /** 全部を読み直す（手元の写しにない Issue を変えたとき） */
  reloadAll: () => Promise<void>;
}

export function useIssues({ owner, repo, setStatus, friendlyError }: RepoScope, deps: IssueDeps) {
  const { labels, milestones, loadLabels, currentUser, eventNotice, estimateUnit, reloadAll } = deps;
  const [issues, setIssues] = useState<GitHubIssue[]>([]);
  const [closedIssues, setClosedIssues] = useState<GitHubIssue[]>([]);
  // いま閉じたもの（完了の知らせの「元に戻す」は、閉じる前の画面から呼ばれるので、閉じたあとの一覧がまだ見えない。#232）
  const justClosed = useRef(new Map<number, GitHubIssue>());
  // 今の一覧と、閉じたがまだ一覧に残っているもの（まとめて閉じる時は、描き直す前に次を閉じる）。マイルストーンの最後のタスクかを見る
  const openNow = useRef(issues);
  openNow.current = issues;
  const closedNow = useRef(new Set<number>());
  useEffect(() => {
    for (const n of closedNow.current) if (!issues.some((i) => i.number === n)) closedNow.current.delete(n);
  }, [issues]);
  // 閉じるときに外した状態（「元に戻す」で付け直す。7-26）
  const statusBefore = useRef(new Map<number, string[]>());

  // --- ロード ---

  const loadIssues = useCallback(async () => {
    try {
      const result = await invoke("list_issues", { owner, repo, issueState: "open" });
      const fresh = JSON.parse(result as string) as GitHubIssue[];
      setIssues((prev) => [...prev.filter((i) => isSending(i.number)), ...fresh]);
    } catch (e) {
      setStatus(friendlyError(e));
    }
  }, [owner, repo]);

  const loadClosedIssues = useCallback(async () => {
    try {
      const result = await invoke("list_issues", { owner, repo, issueState: "closed" });
      setClosedIssues(JSON.parse(result as string));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  const reloadCached = useCallback(async () => {
    if (!owner || !repo) return;
    try {
      const [open, closed] = await Promise.all([
        invoke("list_issues", { owner, repo, issueState: "open", cached: true }),
        invoke("list_issues", { owner, repo, issueState: "closed", cached: true }),
      ]);
      const fresh = JSON.parse(open as string) as GitHubIssue[];
      setIssues((prev) => [...prev.filter((i) => isSending(i.number)), ...fresh]);
      setClosedIssues(JSON.parse(closed as string));
    } catch (e) {
      console.error(e);
    }
  }, [owner, repo]);

  /** 送ったラベルが付いていなければ（GitHub は、書き込みの権限がない人のラベルの変更を、エラーにせず捨てる）、そう出す。
   *  返ってきた Issue を返す（送信待ちのとき・読めないときは null） */
  function checkLabelsApplied(result: unknown, requested: string[]): GitHubIssue | null {
    if (isPending(result)) return null;
    let issue: GitHubIssue;
    try {
      issue = JSON.parse(result as string) as GitHubIssue;
    } catch {
      return null;
    }
    if (!Array.isArray(issue.labels)) return null;
    // 付けたときに新しく作られたラベルを、設定のラベルの一覧や絞り込みにも出す（7-27）
    if (hasUnlistedLabel(labels, issue.labels)) void loadLabels();
    if (!labelsApplied(requested, issue.labels)) {
      setStatus(tr("ラベルを変えられませんでした（このリポジトリに書き込む権限がありません）"));
    }
    return issue;
  }

  /** プロジェクトを切り替える・ログアウトするとき、前の Issue を消す */
  function clear() {
    setIssues([]);
    setClosedIssues([]);
  }

  // --- Issue操作 ---

  /** GitHub に書けなかったときの知らせを出し、そのわけを返す。書き込む権限がないときは、GitHub の英語の文ではなく、わけを出す（L-14・7-19） */
  function failed(n: number, e: unknown): string {
    const why = writeDenied(e)
      ? tr("{issueRef} を変えられませんでした（このリポジトリに書き込む権限がありません）", { issueRef: issueRef(n) })
      : tr("エラー: ") + e;
    setStatus(why);
    return why;
  }

  /** 閉じた時の通知。マイルストーンの最後のタスクなら、達成の通知にする（同じ操作で 2 通送らない） */
  function closedNotice(issue: GitHubIssue | undefined, title: string, how: string) {
    const plain = eventNotice("issue_closed", title, how);
    const ms = issue?.milestone;
    if (!ms || openNow.current.some((i) => i.milestone?.number === ms.number && i.number !== issue.number && !closedNow.current.has(i.number))) return plain;
    const cleared = eventNotice("milestone_cleared", title, `${how}\nマイルストーン「${ms.title}」のタスクが全部終わりました`);
    if (cleared && plain?.card.everyone) cleared.card.everyone = true;
    return cleared ?? plain;
  }

  /** Issue を閉じる。状態のラベルは、同じ書き込みで外す（7-26）。reason で閉じ方（完了・予定なし・重複）を選べる。重複なら、元の Issue も渡す */
  async function closeIssue(n: number, reason?: CloseReason, duplicateOf?: GitHubIssue): Promise<WriteFailure> {
    try {
      const closedIssue = issues.find((i) => i.number === n);
      const issueTitle = closedIssue?.title || issueRef(n);
      if (reason === "duplicate" && !duplicateOf?.id) {
        throw new Error(tr("元の Issue がまだ GitHub にないので、重複として閉じられません"));
      }
      const how = reason === "not_planned" ? "予定なしとして閉じました" : reason === "duplicate" ? `${issueRef(duplicateOf!.number)} の重複として閉じました` : "完了しました";
      const { labels: rest, status } = labelsOnClose((closedIssue?.labels ?? []).map((l) => l.name));
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: null, body: null, issueState: "closed", labels: rest, milestone: null, assignees: null,
        stateReason: reason ?? null,
        duplicateIssueId: reason === "duplicate" ? duplicateOf!.id : null,
        notice: closedNotice(closedIssue, issueTitle, how),
      });
      closedNow.current.add(n);
      const pending = isPending(result);
      // 画面の文（今の言語）。Discord などへの通知（how）は日本語のまま
      const shown =
        reason === "not_planned"
          ? tr("予定なしとして閉じました")
          : reason === "duplicate"
            ? tr("{ref} の重複として閉じました", { ref: issueRef(duplicateOf!.number) })
            : tr("完了");
      setStatus(`${issueRef(n)} ${shown}${pending ? PENDING_NOTE : ""}`);
      // 楽観的更新: openから除去し、closedに追加（副作用をupdater外に分離）
      setIssues((prev) => prev.filter((i) => i.number !== n));
      if (closedIssue) {
        statusBefore.current.set(n, status);
        const nowClosed: GitHubIssue = { ...closedIssue, labels: rest ? closedIssue.labels.filter((l) => rest.includes(l.name)) : closedIssue.labels, state: "closed", state_reason: reason ?? "completed", closed_at: new Date().toISOString() };
        setClosedIssues((prev) => [nowClosed, ...prev]);
        justClosed.current.set(n, nowClosed);
      }
      adjustParentOf(closedIssue, 1);
      return null;
    } catch (e) {
      const why = failed(n, e);
      await loadIssues();
      return why;
    }
  }

  /** 開き直す。状態は「未整理」になる。undo（閉じた知らせの「元に戻す」）なら、閉じる前の状態に戻す（7-26） */
  async function reopenIssue(n: number, undo = false): Promise<WriteFailure> {
    try {
      const reopenedIssue = closedIssues.find((i) => i.number === n) ?? justClosed.current.get(n);
      justClosed.current.delete(n);
      const issueTitle = reopenedIssue?.title || issueRef(n);
      const names = reopenedIssue ? labelsOnReopen(reopenedIssue.labels.map((l) => l.name), undo ? statusBefore.current.get(n) : undefined) : null;
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: null, body: null, issueState: "open", labels: names, milestone: null, assignees: null,
        notice: eventNotice("issue_reopened", issueTitle, "もう一度開きました"),
      });
      const pending = isPending(result);
      setStatus(tr("{issueRef} 再開{v}", { issueRef: issueRef(n), v: pending ? PENDING_NOTE : "" }));
      // 楽観的更新: closedから除去し、openに追加（副作用をupdater外に分離）
      setClosedIssues((prev) => prev.filter((i) => i.number !== n));
      if (reopenedIssue) {
        const shown = names?.map((name) => reopenedIssue.labels.find((l) => l.name === name) ?? labels.find((l) => l.name === name) ?? { name, color: "cccccc" });
        setIssues((prev) => [{ ...reopenedIssue, labels: shown ?? reopenedIssue.labels, state: "open", closed_at: null }, ...prev.filter((i) => i.number !== n)]);
      }
      if (names) checkLabelsApplied(result, names);
      adjustParentOf(reopenedIssue, -1);
      return null;
    } catch (e) {
      const why = failed(n, e);
      await loadIssues();
      return why;
    }
  }

  async function promoteIssue(n: number) {
    try {
      const issue = issues.find((i) => i.number === n);
      if (!issue) return;
      const newLabels = issue.labels
        .map((l) => l.name)
        .filter((name) => name !== "種別:メモ")
        .concat(["種別:イシュー"]);
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: null, body: null, issueState: null, labels: newLabels, milestone: null, assignees: null,
        notice: eventNotice("issue_promoted", issue.title, "メモをタスクに変更しました"),
      });
      const pending = isPending(result);
      setStatus(tr("{issueRef} をイシューに昇華{v}", { issueRef: issueRef(n), v: pending ? PENDING_NOTE : "" }));
      // 楽観的更新: ラベルをローカルで更新
      const updatedLabelObjs = issue.labels
        .filter((l) => l.name !== "種別:メモ")
        .concat([labels.find((l) => l.name === "種別:イシュー") || { name: "種別:イシュー", color: "0E8A16" }]);
      setIssues((prev) =>
        prev.map((i) => i.number === n ? { ...i, labels: updatedLabelObjs } : i)
      );
      // ラベルが捨てられていたら、GitHub の今の内容に戻す
      const returned = checkLabelsApplied(result, newLabels);
      if (returned && !labelsApplied(newLabels, returned.labels)) {
        setIssues((prev) => prev.map((i) => (i.number === n ? returned : i)));
      }
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      await loadIssues();
    }
  }

  async function assignToMe(n: number) {
    if (!currentUser) return;
    try {
      const issue = issues.find((i) => i.number === n);
      if (!issue) return;
      const currentAssignees = issue.assignees?.map((a) => a.login) || [];
      if (currentAssignees.includes(currentUser)) {
        return; // 既に担当者
      }
      const newAssignees = [...currentAssignees, currentUser];
      // 楽観的更新
      setIssues((prev) =>
        prev.map((i) =>
          i.number === n
            ? { ...i, assignees: [...(i.assignees || []), { login: currentUser, avatar_url: `https://github.com/${encodeURIComponent(currentUser)}.png?size=40` }] }
            : i
        )
      );
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: null, body: null, issueState: null, labels: null, milestone: null, assignees: newAssignees,
      });
      setStatus(tr("{issueRef} → 自分に担当割り当て{v}", { issueRef: issueRef(n), v: isPending(result) ? PENDING_NOTE : "" }));
    } catch (e) {
      setStatus(tr("エラー: ") + e);
      await loadIssues();
    }
  }

  async function changeIssueStatus(n: number, newStatusLabel: string): Promise<WriteFailure> {
    try {
      const issue = issues.find((i) => i.number === n);
      if (!issue) return null;
      const newLabelNames = issue.labels
        .map((l) => l.name)
        .filter((name) => !name.startsWith("状態:"));
      if (newStatusLabel) {
        newLabelNames.push(newStatusLabel);
      }
      // 楽観的更新: 先にローカルを更新してから API を呼ぶ
      const newLabelObjs = issue.labels.filter((l) => !l.name.startsWith("状態:"));
      if (newStatusLabel) {
        const statusLabelObj = labels.find((l) => l.name === newStatusLabel);
        newLabelObjs.push(statusLabelObj || { name: newStatusLabel, color: "cccccc" });
      }
      setIssues((prev) =>
        prev.map((i) => i.number === n ? { ...i, labels: newLabelObjs } : i)
      );
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: null, body: null, issueState: null, labels: newLabelNames, milestone: null, assignees: null,
        notice: eventNotice("status_changed", issue.title, statusText(issue.labels.find((l) => l.name.startsWith("状態:"))?.name, newStatusLabel)),
      });
      const pending = isPending(result);
      setStatus(`${issueRef(n)} → ${newStatusLabel ? tr(newStatusLabel) : tr("未分類")}${pending ? PENDING_NOTE : ""}`);
      // ラベルが捨てられていたら（付箋は動いていない）、GitHub の今の内容に戻す
      const returned = checkLabelsApplied(result, newLabelNames);
      if (returned && !labelsApplied(newLabelNames, returned.labels)) {
        setIssues((prev) => prev.map((i) => (i.number === n ? returned : i)));
      }
      return null;
    } catch (e) {
      const why = failed(n, e);
      await loadIssues();
      return why;
    }
  }

  // --- Issue を作る: すぐ一覧に「送っています…」の仮の Issue を出し、GitHub から返事が来たら置き換える ---

  /** 送っているあいだの仮の Issue の、送り直しに要るもの（送れなかったときの「もう一度」） */
  type Send = {
    title: string; body: string; labels: string[]; milestone: number | null; assignees: string[] | null; notice: string; done: string;
    /** 送る前にすること（見積もりのラベルを作るなど。もう一度のときも、もう一度する） */
    prepare?: () => Promise<void>;
    /** 届いて番号が付いたら（リマインダーを付けるなど。もう一度で届いたときも） */
    onCreated?: (n: number) => Promise<void> | void;
  };
  const sends = useRef(new Map<number, Send>());
  // 今のリポジトリ（送っているあいだにプロジェクトを切り替えたら、返事を今の一覧に入れない）
  const repoNow = useRef("");
  repoNow.current = `${owner}/${repo}`;

  /** 仲間の変更を読み直す（#269）。変わった Issue だけを GitHub から読み、変わっていないものは今のオブジェクトのまま */
  const refreshRemote = useCallback(async () => {
    if (!owner || !repo) return;
    const from = `${owner}/${repo}`;
    const result = await invoke<string>("refresh_issues", { owner, repo });
    if (repoNow.current !== from) return; // 読んでいるあいだに、ほかのプロジェクトへ切り替えた
    const { open, closed } = JSON.parse(result) as { open: GitHubIssue[]; closed: GitHubIssue[] };
    setIssues((prev) => {
      const sending = prev.filter((i) => isSending(i.number));
      const merged = mergeIssueList(prev.filter((i) => !isSending(i.number)), open);
      return sending.length === 0 ? merged : [...sending, ...merged];
    });
    setClosedIssues((prev) => mergeIssueList(prev, closed));
  }, [owner, repo]);

  /** 番号のタスクを、閉じたものも含めて探す。手元の一覧になければ、GitHub から読み直して探す（仲間が作ったばかりのもの。7-25） */
  async function findIssue(n: number): Promise<GitHubIssue | null> {
    const here = [...issues, ...closedIssues].find((i) => i.number === n);
    if (here) return here;
    const { open, closed } = JSON.parse(await invoke<string>("refresh_issues", { owner, repo })) as { open: GitHubIssue[]; closed: GitHubIssue[] };
    return [...open, ...closed].find((i) => i.number === n) ?? null;
  }

  /**
   * プルリクのマージで GitHub が閉じた Issue の、状態のラベルを外す（7-26）。
   * 閉じるのは GitHub がするので、閉じ終わるのを待ってから外す（10 秒待っても閉じなければ、何もしない）
   */
  async function clearStatusAfterMerge(numbers: number[]) {
    const from = `${owner}/${repo}`;
    let left = numbers;
    try {
      for (let k = 0; left.length > 0 && k < 5; k++) {
        await new Promise((done) => window.setTimeout(done, 2000));
        if (repoNow.current !== from) return; // 待っているあいだに、ほかのプロジェクトへ切り替えた
        const { open, closed } = JSON.parse(await invoke<string>("refresh_issues", { owner, repo })) as { open: GitHubIssue[]; closed: GitHubIssue[] };
        for (const issue of closed.filter((i) => left.includes(i.number))) {
          left = left.filter((n) => n !== issue.number);
          // マージで、マイルストーンの最後のタスクが終わった
          const ms = issue.milestone;
          if (ms && left.length === 0 && !open.some((i) => i.milestone?.number === ms.number)) {
            notifyEvent(owner, repo, issue.number, "milestone_cleared", issue.title, `マイルストーン「${ms.title}」のタスクが全部終わりました`);
          }
          const { labels: rest } = labelsOnClose(issue.labels.map((l) => l.name));
          if (!rest) continue;
          await invokeWrite("update_issue", {
            owner, repo, issueNumber: issue.number,
            title: null, body: null, issueState: null, labels: rest, milestone: null, assignees: null,
          });
        }
      }
      await refreshRemote();
    } catch (e) {
      // 外せなくても、マージはできている（閉じたタスクは、アプリの中では「完了」と出る）
      console.error(e);
    }
  }

  /** 仮の Issue（ラベルの色・マイルストーンは、今わかっているもので） */
  function placeholder(n: number, send: Send): GitHubIssue {
    const now = new Date().toISOString();
    return {
      number: n,
      title: send.title,
      body: send.body,
      state: "open",
      labels: send.labels.map((name) => ({ name, color: labels.find((l) => l.name === name)?.color ?? "ededed" })),
      milestone: milestones.find((m) => m.number === send.milestone) ?? null,
      assignees: (send.assignees ?? []).map((login) => ({ login, avatar_url: "" })),
      comments: 0,
      created_at: now,
      updated_at: now,
      _sending: true,
    } as GitHubIssue;
  }

  /** 送る（はじめてと、もう一度）。返事が来たら仮の Issue を置き換える。送れなければ「送れませんでした」にして、わけを返す */
  async function send(temp: number, one: Send): Promise<number> {
    const sentFrom = `${owner}/${repo}`;
    try {
      await one.prepare?.();
      const result = await invokeWrite("create_issue", {
        owner, repo,
        title: one.title, body: one.body,
        labels: one.labels,
        milestone: one.milestone,
        assignees: one.assignees,
        notice: eventNotice("issue_created", one.title, createdText(one.notice, one.assignees, currentUser), { calls: one.assignees ?? [] }),
      });
      const pending = isPending(result);
      setStatus(`${one.done}${pending ? PENDING_NOTE : ""}`);
      sends.current.delete(temp);
      if (repoNow.current !== sentFrom) return 0; // もう別のプロジェクトを見ている（一覧は作り直された）
      // 返事の Issue に置き換える（送信待ちなら仮の番号）
      try {
        const newIssue = JSON.parse(result as string) as GitHubIssue;
        if (one.labels.length > 0) checkLabelsApplied(result, one.labels);
        setIssues((prev) => [newIssue, ...prev.filter((i) => i.number !== temp && i.number !== newIssue.number)]);
        if (one.onCreated) Promise.resolve(one.onCreated(newIssue.number)).catch((e) => setStatus(friendlyError(e)));
        return newIssue.number;
      } catch {
        setIssues((prev) => prev.filter((i) => i.number !== temp));
        await loadIssues();
        return 0;
      }
    } catch (e) {
      const why = friendlyError(e);
      if (repoNow.current !== sentFrom) sends.current.delete(temp); // 仮の Issue は、切り替えたときに一覧ごと消えている
      setIssues((prev) => prev.map((i) => (i.number === temp ? { ...i, _sending: false, _failed: why } : i)));
      setStatus(tr("送れませんでした: ") + why);
      throw e;
    }
  }

  /** 仮の Issue を一覧のいちばん上に出してから、送る */
  async function start(one: Send): Promise<number> {
    const temp = nextSendingNumber();
    sends.current.set(temp, one);
    setIssues((prev) => [placeholder(temp, one), ...prev]);
    return send(temp, one);
  }

  async function createIssue(
    title: string, body: string, labelList: string[], milestone: number | null, assignees?: string[],
    extra?: Pick<Send, "prepare" | "onCreated">,
  ): Promise<number> {
    return start({ title, body, labels: labelList, milestone, assignees: assignees ?? null, notice: "作成しました", done: tr("Issueを作成しました"), ...extra });
  }

  async function createMemo(text: string, theme: string) {
    await start({
      title: text,
      body: "",
      labels: ["種別:メモ", "状態:未整理", theme].filter(Boolean),
      milestone: null,
      assignees: currentUser ? [currentUser] : null,
      notice: "メモを追加しました",
      done: tr("メモを投入しました"),
    });
  }

  /** 送れなかった仮の Issue を、もう一度送る */
  async function retrySending(temp: number) {
    const one = sends.current.get(temp);
    if (!one) return;
    setIssues((prev) => prev.map((i) => (i.number === temp ? { ...i, _sending: true, _failed: undefined } : i)));
    await send(temp, one).catch(() => {});
  }

  /** 送れなかった仮の Issue を、やめる（一覧から消す） */
  function discardSending(temp: number) {
    sends.current.delete(temp);
    setIssues((prev) => prev.filter((i) => i.number !== temp));
  }

  // --- タスクトグル用の本文更新（ローカル即時反映） ---

  async function updateIssueBody(issueNumber: number, newBody: string) {
    try {
      const todo = todoText(newBody);
      const issueTitle = [...issues, ...closedIssues].find((i) => i.number === issueNumber)?.title || issueRef(issueNumber);
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber,
        title: null, body: newBody, issueState: null, labels: null, milestone: null, assignees: null,
        notice: todo ? eventNotice("todo_toggled", issueTitle, todo) : null,
      });
      const pending = isPending(result);
      if (pending) setStatus(tr("{issueRef} の本文を変更しました{PENDING_NOTE}", { issueRef: issueRef(issueNumber), PENDING_NOTE }));
      // ローカルのissue一覧も即座に更新して再レンダリングに反映
      setIssues((prev) =>
        prev.map((i) => i.number === issueNumber ? { ...i, body: newBody } : i)
      );
      setClosedIssues((prev) =>
        prev.map((i) => i.number === issueNumber ? { ...i, body: newBody } : i)
      );
    } catch (e) {
      setStatus(tr("タスク更新エラー: ") + e);
      throw e;
    }
  }

  // --- Issue編集 ---

  async function updateIssue(
    n: number,
    updates: { title?: string; body?: string; labels?: string[]; assignees?: string[]; milestone?: number | null }
  ): Promise<WriteFailure> {
    try {
      const current = [...issues, ...closedIssues].find((i) => i.number === n);
      const title = updates.title ?? current?.title ?? issueRef(n);
      const changed = updatedText(current, updates, milestones);
      const result = await invokeWrite("update_issue", {
        owner, repo, issueNumber: n,
        title: updates.title ?? null,
        body: updates.body ?? null,
        issueState: null,
        labels: updates.labels ?? null,
        milestone: updates.milestone !== undefined ? (updates.milestone ?? 0) : null,
        assignees: updates.assignees ?? null,
        notice: changed ? eventNotice("issue_updated", title, changed, { calls: newAssignees(current, updates.assignees) }) : null,
      });
      const pending = isPending(result);
      setStatus(tr("{issueRef} を更新しました{v}", { issueRef: issueRef(n), v: pending ? PENDING_NOTE : "" }));
      if (updates.labels) checkLabelsApplied(result, updates.labels);
      // 楽観的更新: APIレスポンスでローカルを即反映
      try {
        const updated = JSON.parse(result as string) as GitHubIssue;
        // 手元の写しにない Issue を送信待ちにしたときは、中身のない結果が返るので読み直す
        if (typeof updated.title !== "string") throw new Error(tr("Issue の内容がありません"));
        setIssues((prev) =>
          prev.map((i) => i.number === n ? updated : i)
        );
        setClosedIssues((prev) =>
          prev.map((i) => i.number === n ? updated : i)
        );
      } catch {
        await reloadAll();
      }
      return null;
    } catch (e) {
      if (!updates.labels || !writeDenied(e)) return failed(n, e);
      const why = tr("ラベルを変えられませんでした（このリポジトリに書き込む権限がありません）");
      setStatus(why);
      return why;
    }
  }

  // --- 見積もり（ラベル「見積:3pt」など） ---

  /** 見積もりのラベル（今の単位の「見積:3pt」など）がリポジトリになければ作る（色をそろえるため。作れなくても、付けるときに GitHub が作る） */
  async function ensureEstimateLabel(value: number) {
    const name = estimateLabel(value, estimateUnit);
    if (labels.some((l) => l.name === name)) return;
    try {
      await invokeWrite("create_label", { owner, repo, name, color: ESTIMATE_COLOR, description: `見積もり（${UNITS[estimateUnit].name}）` });
      await loadLabels();
    } catch {
      // つながらないとき・もうあるときなど。付けるときに GitHub が作る
    }
  }

  /** Issue の見積もりを、今の単位で付け替える（null なら外す） */
  async function setEstimate(n: number, value: number | null) {
    const current = [...issues, ...closedIssues].find((i) => i.number === n);
    if (!current) return;
    if (value !== null) await ensureEstimateLabel(value);
    await updateIssue(n, { labels: withEstimate(current.labels.map((l) => l.name), value, estimateUnit) });
  }

  // --- コメント ---

  /** コメントを読む。読めなかったら投げる（上のバーにも出す。読み直しで、出ている一覧を空にしないように） */
  async function listComments(issueNumber: number): Promise<GitHubComment[]> {
    try {
      const result = await invoke("list_comments", { owner, repo, issueNumber });
      return JSON.parse(result as string);
    } catch (e) {
      setStatus(tr("コメント取得エラー: ") + e);
      throw e;
    }
  }

  /** コメントを送る。作ったコメントを返す（つながらないときは、送信待ちのコメント。_pending） */
  async function createComment(issueNumber: number, body: string): Promise<GitHubComment | null> {
    try {
      const issueTitle = [...issues, ...closedIssues].find((i) => i.number === issueNumber)?.title || issueRef(issueNumber);
      const result = await invokeWrite("create_comment", {
        owner, repo, issueNumber, body,
        notice: isHelp(body)
          ? eventNotice("help_asked", issueTitle, helpText(body), { calls: parseHelp(body).to })
          : isHelpDone(body)
            ? eventNotice("help_done", issueTitle, "解決しました", { calls: mentioned(body) })
            : eventNotice("comment_added", issueTitle, excerpt(body), { calls: mentioned(body) }),
      });
      noteReplied(owner, repo, issueNumber);
      setStatus(tr("{issueRef} にコメントを追加{v}", { issueRef: issueRef(issueNumber), v: isPending(result) ? PENDING_NOTE : "" }));
      try {
        return JSON.parse(result as string) as GitHubComment;
      } catch {
        return null;
      }
    } catch (e) {
      setStatus(tr("コメントを送れませんでした: ") + friendlyError(e));
      throw e;
    }
  }

  /** 自分のコメントを編集する（#567）。base は編集を始めたときの文。できなければ、わけの文を投げる */
  async function updateComment(issueNumber: number, commentId: number, body: string, base: string): Promise<GitHubComment> {
    try {
      const result = (await invoke("update_comment", { owner, repo, issueNumber, commentId, body, base })) as string;
      setStatus(tr("{issueRef} のコメントを編集{v}", { issueRef: issueRef(issueNumber), v: isPending(result) ? PENDING_NOTE : "" }));
      return JSON.parse(result) as GitHubComment;
    } catch (e) {
      // 404 は、ほかの所でコメントが消された（リポジトリが見つからない、の文にしない）
      throw tr("コメントを編集できませんでした: ") + (String(e).startsWith("HTTP 404") ? tr("このコメントは見つかりません") : friendlyError(e));
    }
  }

  // --- Issue テンプレート（.github/ISSUE_TEMPLATE） ---

  async function listIssueTemplates(): Promise<IssueTemplate[]> {
    return await invoke<IssueTemplate[]>("list_issue_templates", { owner, repo });
  }

  /** テンプレートをリポジトリに置く（1 つのコミット）。置いたあとの一覧を返す */
  async function addIssueTemplates(templates: IssueTemplate[]): Promise<IssueTemplate[]> {
    const names = templates.map((t) => t.name.replace(/^\S+\s/, "")).join(tr("・"));
    const list = await invoke<IssueTemplate[]>("add_issue_templates", { owner, repo, templates, message: `Issue テンプレートを追加（${names}）` });
    setStatus(tr("Issue テンプレートを置きました（{names}）", { names }));
    return list;
  }

  // --- 変更の履歴（タイムライン）。つながらないときは前に読んだもの（#274） ---

  /** 変更の履歴と、前に読んだものを出したときの読んだ時刻（Issue の詳細で「いつ読んだものか」を出す） */
  async function listTimelineAt(issueNumber: number): Promise<TimelineResult> {
    const result = JSON.parse((await invoke("list_issue_timeline", { owner, repo, issueNumber })) as string) as { events?: TimelineEvent[]; cached_at?: string | null };
    return { events: result.events ?? [], cachedAt: result.cached_at ?? null };
  }

  /** 変更の履歴（出来事だけ。チームの進みなど） */
  async function listTimeline(issueNumber: number): Promise<TimelineEvent[]> {
    return (await listTimelineAt(issueNumber)).events;
  }

  // --- サブイシュー（親子）。つながっているときだけ使える ---

  /** 手元の一覧（開いている・閉じた）の Issue を書き換える */
  function patchIssue(n: number, change: (i: GitHubIssue) => GitHubIssue) {
    setIssues((prev) => prev.map((i) => (i.number === n ? change(i) : i)));
    setClosedIssues((prev) => prev.map((i) => (i.number === n ? change(i) : i)));
  }

  /** 子を閉じた・開き直したら、同じリポジトリの親の「完了した子の数」も合わせる */
  function adjustParentOf(child: GitHubIssue | undefined, completed: number) {
    const parent = parseIssueApiUrl(child?.parent_issue_url);
    if (parent && isSameRepo(parent, owner, repo)) {
      patchIssue(parent.number, (i) => ({ ...i, sub_issues_summary: adjustSummary(i.sub_issues_summary, 0, completed) }));
    }
  }

  async function listSubIssues(parent: number): Promise<GitHubIssue[]> {
    const result = await invoke("list_sub_issues", { owner, repo, issueNumber: parent });
    return JSON.parse(result as string);
  }

  /** 子にする（ほかの親の子なら、付け替える）。つながらないとき・まだ GitHub に送っていない Issue（仮の番号）は、送信待ちに並べる（#273） */
  async function addSubIssue(parent: number, child: GitHubIssue): Promise<boolean> {
    const oldParent = parseIssueApiUrl(child.parent_issue_url);
    const result = await invokeWrite("add_sub_issue", { owner, repo, issueNumber: parent, childNumber: child.number, replaceParent: !!oldParent });
    const done = child.state === "closed" ? 1 : 0;
    if (oldParent && isSameRepo(oldParent, owner, repo)) {
      patchIssue(oldParent.number, (i) => ({ ...i, sub_issues_summary: adjustSummary(i.sub_issues_summary, -1, -done) }));
    }
    patchIssue(parent, (i) => ({ ...i, sub_issues_summary: adjustSummary(i.sub_issues_summary, 1, done) }));
    patchIssue(child.number, (i) => ({ ...i, parent_issue_url: issueApiUrl(owner, repo, parent) }));
    setStatus(tr("{issueRef} を {issueRef2} の子にしました", { issueRef: issueRef(child.number), issueRef2: issueRef(parent) }) + (isPending(result) ? PENDING_NOTE : ""));
    return isPending(result);
  }

  /** 子の Issue を作って、つなぐ。ラベルは「種別:イシュー」「状態:未整理」と親のセクション、マイルストーンは親と同じ */
  async function createSubIssue(parent: GitHubIssue, title: string): Promise<GitHubIssue> {
    const labelNames = ["種別:イシュー", "状態:未整理", ...parent.labels.map((l) => l.name).filter(isSectionLabel)];
    const result = await invokeWrite("create_issue", {
      owner, repo,
      title, body: "",
      labels: labelNames,
      milestone: parent.milestone?.number ?? null,
      assignees: null,
      notice: eventNotice("issue_created", title, `作成しました（親: ${issueRef(parent.number)} ${parent.title}）`),
    });
    const created = JSON.parse(result as string) as GitHubIssue;
    setIssues((prev) => [created, ...prev.filter((i) => i.number !== created.number)]);
    // まだ送れていない Issue（仮の番号）も、送信待ちのままつなぐ（#273）
    const linkPending = await addSubIssue(parent.number, created);
    return { ...created, parent_issue_url: issueApiUrl(owner, repo, parent.number), _pending: isPending(result) || linkPending || undefined };
  }

  /** 子から外す（Issue は消えない）。つながらないときは送信待ちに並べる（#273） */
  async function removeSubIssue(parent: number, child: GitHubIssue): Promise<boolean> {
    const result = await invokeWrite("remove_sub_issue", { owner, repo, issueNumber: parent, childNumber: child.number });
    patchIssue(parent, (i) => ({ ...i, sub_issues_summary: adjustSummary(i.sub_issues_summary, -1, child.state === "closed" ? -1 : 0) }));
    patchIssue(child.number, (i) => ({ ...i, parent_issue_url: null }));
    setStatus(tr("{issueRef} を {issueRef2} の子から外しました", { issueRef: issueRef(child.number), issueRef2: issueRef(parent) }) + (isPending(result) ? PENDING_NOTE : ""));
    return isPending(result);
  }

  return {
    issues, closedIssues,
    loadIssues, loadClosedIssues, reloadCached, refreshRemote, findIssue, clear,
    closeIssue, reopenIssue, clearStatusAfterMerge, promoteIssue, changeIssueStatus, assignToMe, createIssue, createMemo, updateIssue, updateIssueBody,
    retrySending, discardSending,
    ensureEstimateLabel, setEstimate,
    listComments, createComment, updateComment,
    listIssueTemplates, addIssueTemplates,
    listTimeline, listTimelineAt,
    listSubIssues, addSubIssue, createSubIssue, removeSubIssue,
  };
}
