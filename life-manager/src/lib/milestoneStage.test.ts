import { describe, expect, it } from "vitest";
import { buildStages, doneRatio } from "./milestoneStage";
import type { GitHubIssue, GitHubMilestone } from "./types";

const ms = (number: number, title: string, extra: Partial<GitHubMilestone> = {}) =>
  ({ number, title, state: "open", due_on: null, closed_at: null, created_at: "2026-12-01T00:00:00Z", description: "", ...extra }) as GitHubMilestone;
const issue = (number: number, milestone: GitHubMilestone, state = "closed") =>
  ({ number, title: `t${number}`, state, labels: [], assignees: [], milestone, body: "", closed_at: "2026-12-10T00:00:00Z" }) as unknown as GitHubIssue;

// UT-89: 閉じたマイルストーンは、タスクのないものも段に出す（6-23 #381）
describe("閉じたマイルストーンの段", () => {
  const open = ms(1, "α", { due_on: "2026-12-20T00:00:00Z" });
  const closedEmpty = ms(2, "タスクなし", { state: "closed", closed_at: "2026-12-05T00:00:00Z", due_on: "2026-12-05T00:00:00Z" });
  const closedWithTask = ms(3, "タスクあり", { state: "closed", closed_at: "2026-12-08T00:00:00Z", due_on: "2026-12-08T00:00:00Z" });

  it("閉じたマイルストーンの一覧を渡すと、タスクのないものも閉じた段として出る", () => {
    const stages = buildStages([open], [], [issue(10, closedWithTask)], "count", "hour", [closedEmpty, closedWithTask]);
    expect(stages.map((s) => [s.ms.title, s.closed])).toEqual([
      ["タスクなし", true],
      ["タスクあり", true],
      ["α", false],
    ]);
    expect(stages[0].total).toBe(0);
    expect(stages[1].done.map((i) => i.number)).toEqual([10]);
  });

  it("閉じたマイルストーンの一覧を渡さなければ、今までどおりタスクの付いたものだけ", () => {
    const stages = buildStages([open], [], [issue(10, closedWithTask)], "count", "hour");
    expect(stages.map((s) => s.ms.title)).toEqual(["タスクあり", "α"]);
  });

  it("閉じたマイルストーンは、タスクから作り直したものより、読んだもの（閉じた日などがある）を使う", () => {
    const fromIssue = { ...closedWithTask, closed_at: null };
    const stages = buildStages([], [], [issue(10, fromIssue)], "count", "hour", [closedWithTask]);
    expect(stages[0].ms.closed_at).toBe("2026-12-08T00:00:00Z");
  });
});

// UT-97（6-27 #405）
describe("doneRatio", () => {
  it("全体があれば、終えた分の割合", () => {
    expect(doneRatio(3, 12, false)).toBe(0.75);
    expect(doneRatio(0, 4, true)).toBe(1);
  });

  it("全体が 0 なら、終えた段は 1、まだの段は 0", () => {
    expect(doneRatio(0, 0, true)).toBe(1);
    expect(doneRatio(0, 0, false)).toBe(0);
  });

  it("タスクのないまま閉じたマイルストーンは、終えた段になる", () => {
    const empty = { number: 9, title: "空", state: "closed", due_on: "2026-12-10T12:00:00Z", closed_at: "2026-12-11T00:00:00Z", created_at: "2026-12-01T00:00:00Z", description: null, open_issues: 0, closed_issues: 0 } as unknown as GitHubMilestone;
    const [stage] = buildStages([], [], [], "count", "pt", [empty]);
    expect(stage.cleared).toBe(true);
    expect(Math.round(doneRatio(stage.remaining, stage.total, stage.cleared) * 100)).toBe(100);
  });
});
