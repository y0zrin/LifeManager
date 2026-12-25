// ヒストリー（チームの動き）と「あなたがすること」を読む。サイドバーの数とおしらせのため、画面を開いていなくても 2 分ごとに読む
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { activityFeed, buildTodos, REPLIED_EVENT, type ActivityFeed, type RepliedDetail } from "../lib/activity";
import { pullVerdicts, type Verdicts } from "../lib/pulls";
import { commitsChecks, type CheckSummary, type Stack } from "../lib/actions";
import type { GitHubIssue } from "../lib/types";

const SEEN_KEEP = 300;

function loadSeen(key: string): string[] {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "[]") as string[];
  } catch {
    return [];
  }
}

/**
 * 担当のタスク・自分のプルリクへのコメントを出し始めた時（この機能の入ったバージョンを、この端末で初めて開いた時）。
 * それより前のコメントは出さない
 */
const COMMENTS_SINCE = (() => {
  const key = "comments-since";
  const now = Date.now();
  try {
    const known = Number(localStorage.getItem(key));
    if (known > 0) return known;
    localStorage.setItem(key, String(now));
  } catch {
    // 覚えられないときは、起動してからのコメントを出す
  }
  return now;
})();

export function useActivity(
  owner: string,
  repo: string,
  me: string,
  enabled: boolean,
  viewing: boolean,
  issues: GitHubIssue[],
  stack: Stack | null,
) {
  const [feed, setFeed] = useState<ActivityFeed | null>(null);
  const [verdicts, setVerdicts] = useState<Record<string, Verdicts>>({});
  const [checks, setChecks] = useState<Record<string, CheckSummary>>({});
  // アプリから返事を書いた番号（buildTodos の replied）
  const [replied, setReplied] = useState<Record<number, string>>({});
  const events = useRef<ActivityFeed["events"]>([]);
  events.current = feed?.events ?? [];
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  // プルリクと、自分のプルリクの承認・修正の依頼・チェックまで読めたか（おしらせが、消えたものの覚えを外してよいか）
  const [pullsSettled, setPullsSettled] = useState(false);
  const seenKey = `activity-seen:${owner}/${repo}`;
  const [seen, setSeen] = useState<string[]>(() => loadSeen(seenKey));
  const target = useRef(`${owner}/${repo}`);
  target.current = `${owner}/${repo}`;

  useEffect(() => setSeen(loadSeen(seenKey)), [seenKey]);

  const load = useCallback(async () => {
    if (!owner || !repo) return;
    const key = `${owner}/${repo}`;
    setLoading(true);
    try {
      const f = await activityFeed(owner, repo);
      if (target.current !== key) return;
      setFeed(f);
      setError(null);
      // 自分のプルリクの、承認・修正の依頼とチェック（どちらも読めなければ出さない）
      const mine = (f.pulls ?? []).filter((p) => p.user.toLowerCase() === me.toLowerCase());
      // 前に読んだもの（つながらない）のときも、読めたことにしない（おしらせが覚えを外さないように。#275）
      if (f.pulls === null || (f.cached_at ?? null) !== null) {
        setPullsSettled(false);
      } else if (mine.length > 0) {
        const v = pullVerdicts(owner, repo, mine.map((p) => p.number)).then((v) => {
          if (target.current === key) setVerdicts(v);
        });
        const c = commitsChecks(owner, repo, mine.map((p) => p.head_sha)).then((c) => {
          if (target.current === key) setChecks(c);
        });
        Promise.all([v, c]).then(
          () => target.current === key && setPullsSettled(true),
          () => target.current === key && setPullsSettled(false),
        );
      } else {
        setVerdicts({});
        setChecks({});
        setPullsSettled(true);
      }
    } catch (e) {
      if (target.current === key) setError(String(e));
    } finally {
      if (target.current === key) setLoading(false);
    }
  }, [owner, repo, me]);

  // 捨てるのは、リポジトリかアカウントが替わった時だけ（スマホは、画面を離れると読むのを止めるが、「あなたがすること」の数は出したままにする）
  useEffect(() => {
    setFeed(null);
    setVerdicts({});
    setChecks({});
    setReplied({});
    setPullsSettled(false);
    setError(null);
  }, [load]);

  // 返事を書いたら、読み直すのを待たずに「〜にコメントしました」を消す。
  // PC の時計は GitHub とずれることがあるので、今の時刻ではなく、読んでいるコメントの時刻で覚える
  useEffect(() => {
    const on = (e: Event) => {
      const { repoKey, number } = (e as CustomEvent<RepliedDetail>).detail;
      if (repoKey !== target.current) return;
      const at = events.current.reduce((max, x) => (x.number === number && x.at > max ? x.at : max), "");
      if (at) setReplied((r) => ({ ...r, [number]: at }));
    };
    window.addEventListener(REPLIED_EVENT, on);
    return () => window.removeEventListener(REPLIED_EVENT, on);
  }, []);

  useEffect(() => {
    if (enabled) load();
  }, [enabled, load]);

  useEffect(() => {
    if (enabled && viewing) load();
  }, [enabled, viewing, load]);

  useEffect(() => {
    if (!enabled) return;
    // 見ていないときも 2 分ごと（おしらせ・助けを求められたのを、早めに知らせるため）
    const t = window.setInterval(load, viewing ? 60000 : 120000);
    return () => window.clearInterval(t);
  }, [enabled, viewing, load]);

  // 最近のコメントの一覧から拾ったもの（GitHub が題名を入れない）には、知っている Issue の題名を足す
  const filled = useMemo<ActivityFeed | null>(() => {
    if (!feed) return null;
    if (!feed.events.some((e) => !e.title && e.number)) return feed;
    const titles = new Map(issues.map((i) => [i.number, i.title]));
    return { ...feed, events: feed.events.map((e) => (!e.title && e.number && titles.has(e.number) ? { ...e, title: titles.get(e.number) ?? null } : e)) };
  }, [feed, issues]);

  const all = useMemo(
    () => buildTodos({ me, pulls: filled?.pulls ?? null, verdicts, checks, issues, events: filled?.events ?? [], stack, commentsSince: COMMENTS_SINCE, replied }),
    [me, filled, verdicts, checks, issues, stack, replied],
  );
  const todos = useMemo(() => all.filter((t) => !seen.includes(t.key)), [all, seen]);

  /** 見た（この PC に覚える。中身が変わると、また出る） */
  const dismiss = useCallback(
    (key: string) => {
      const next = [...seen.filter((k) => k !== key), key].slice(-SEEN_KEEP);
      setSeen(next);
      try {
        localStorage.setItem(seenKey, JSON.stringify(next));
      } catch {
        // 覚えられなくても、今は消える
      }
    },
    [seen, seenKey],
  );

  return { feed: filled, error, loading, reload: load, todos, all, dismiss, pullsSettled };
}

export type ActivityState = ReturnType<typeof useActivity>;
