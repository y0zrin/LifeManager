// 「あなたがすること」のうち、担当のタスクと自分のプルリクに付いたコメント（#564）
import { describe, expect, it } from "vitest";
import { buildTodos, HELP_DONE_MARK, plainParts, type ActivityEvent, type ActivityPull } from "./activity";
import type { GitHubIssue } from "./types";

const NOW = Date.parse("2026-12-25T12:00:00Z");
/** min 分前 */
const ago = (min: number) => new Date(NOW - min * 60000).toISOString().replace(".000Z", "Z");
const DAY = 24 * 60;

const issue = (number: number, assignee: string, state = "open") =>
  ({ number, title: "ジャンプ", state, body: "", labels: [], milestone: null, assignees: [{ login: assignee, avatar_url: "" }] }) as unknown as GitHubIssue;
const pull = (number: number, user: string): ActivityPull => ({ number, title: "着地の音", user, draft: false, head_sha: "s", updated_at: ago(0), requested_reviewers: [] });
let id = 0;
const comment = (number: number, actor: string, min: number, body = "ここはどうする？", more: Partial<ActivityEvent> = {}): ActivityEvent =>
  ({ id: `c${++id}`, type: "IssueCommentEvent", action: "created", number, title: "題", actor, at: ago(min), body, mentions: [], ...more });
const todos = (events: ActivityEvent[], more: Partial<Parameters<typeof buildTodos>[0]> = {}) =>
  buildTodos({ me: "Me", pulls: [pull(24, "me"), pull(25, "ken")], verdicts: {}, checks: {}, issues: [issue(11, "me"), issue(12, "ken")], events, stack: null, now: NOW, ...more });
const lines = (...a: Parameters<typeof todos>) => todos(...a).map((t) => plainParts(t.parts));

describe("担当のタスク・自分のプルリクへのコメント", () => {
  it("@ がなくても出す。ほかの人の担当・ほかの人のプルリクでは出さない", () => {
    const list = todos([comment(11, "ken", 5), comment(12, "ken", 5), comment(24, "hana", 9, "いいね", { pull: true }), comment(25, "hana", 9, "いいね", { pull: true })]);
    expect(list.map((t) => plainParts(t.parts))).toEqual(["ken が、担当の #11 題 にコメントしました", "hana が、あなたのプルリク #24 題 にコメントしました"]);
    expect(list.map((t) => t.target)).toEqual([{ kind: "issue", number: 11 }, { kind: "pull", number: 24 }]);
    expect(list[0].detail).toBe("ここはどうする？");
  });

  it("続いたコメントは、いちばん新しい 1 つにまとめる（鍵が変わるので、また知らせる）", () => {
    const [a, b] = [comment(11, "ken", 30), comment(11, "hana", 5)];
    expect(todos([b, a]).map((t) => t.key)).toEqual([`comment:${b.id}`]);
    expect(todos([a]).map((t) => t.key)).toEqual([`comment:${a.id}`]);
  });

  it("自分・ボットのコメントでは出さず、自分が書いたあとは消える。そのあとにまた付いたら出す", () => {
    expect(lines([comment(11, "me", 5)])).toEqual([]);
    expect(lines([comment(11, "github-actions[bot]", 5)])).toEqual([]);
    expect(lines([comment(11, "me", 5), comment(11, "ken", 9)])).toEqual([]);
    expect(lines([comment(11, "ken", 2), comment(11, "me", 5), comment(11, "ken", 9)])).toHaveLength(1);
    // ボットが後から書いても、人のコメントは残る
    expect(lines([comment(11, "github-actions[bot]", 1), comment(11, "ken", 2)])).toHaveLength(1);
  });

  it("アプリから返事を書いたら、GitHub の出来事に出る前でも消える", () => {
    const e = comment(11, "ken", 5);
    expect(lines([e], { replied: { 11: e.at } })).toEqual([]);
    expect(lines([comment(11, "ken", 1), e], { replied: { 11: e.at } })).toHaveLength(1);
  });

  it("名前を呼ばれたコメントは、名前を呼ばれた の 1 行だけ", () => {
    const list = todos([comment(11, "ken", 5, "@me どう？", { mentions: ["me"] })]);
    expect(list.map((t) => t.key.split(":")[0])).toEqual(["mention"]);
  });

  it("担当になる前・更新する前・14 日より前のコメントと、閉じたタスクのコメントは出さない", () => {
    const assigned: ActivityEvent = { id: "a1", type: "IssuesEvent", action: "assigned", number: 11, title: "題", actor: "me", assignee: "me", at: ago(10) };
    expect(lines([assigned, comment(11, "ken", 20)])).toEqual([]);
    expect(lines([comment(11, "ken", 5), assigned])).toHaveLength(1);
    expect(lines([comment(11, "ken", 20)], { commentsSince: NOW - 10 * 60000 })).toEqual([]);
    expect(lines([comment(11, "ken", 15 * DAY)])).toEqual([]);
    expect(lines([comment(11, "ken", 5)], { issues: [issue(11, "me", "closed")] })).toEqual([]);
  });

  it("プルリクは、行のコメントと、本文のあるレビューのコメントも出す。直した時は出さない", () => {
    expect(lines([comment(24, "hana", 5, "ここ", { type: "PullRequestReviewCommentEvent" })])).toHaveLength(1);
    expect(lines([comment(24, "hana", 5, "全体は", { type: "PullRequestReviewEvent", review_state: "commented" })])).toHaveLength(1);
    expect(lines([comment(24, "hana", 5, "", { type: "PullRequestReviewEvent", review_state: "commented" })])).toEqual([]);
    expect(lines([comment(24, "hana", 5, "よい", { type: "PullRequestReviewEvent", review_state: "approved" })])).toEqual([]);
    expect(lines([comment(11, "ken", 5, "直した", { action: "edited" })])).toEqual([]);
  });

  it("ほかの人どうしの 🆘 の解決も、担当のタスクならコメントとして出す", () => {
    expect(lines([comment(11, "ken", 5, `✅ **解決しました**\n\n${HELP_DONE_MARK}`)])).toHaveLength(1);
  });
});
