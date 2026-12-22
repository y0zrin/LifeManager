import { describe, expect, it } from "vitest";
import cases from "./fixtures/marks.json";
import { splitAppMarks } from "./bodyMarks";
import { estimateOf } from "./estimate";
import { computeProgress, parseDependencies, parseGanttDates } from "./ganttParser";
import type { GitHubIssue } from "./types";

// UT-130（1.1 単体テスト仕様書）: 本文の印と見積もりを、画面とコマンドで同じに読む（変更 23）。コマンドの側は src-tauri/src/marks.rs
describe("本文の印と見積もり", () => {
  it.each(cases)("$name", (c) => {
    const issue = { state: c.closed ? "closed" : "open", body: c.body, labels: c.labels.map((name) => ({ name })) } as unknown as GitHubIssue;
    const dates = parseGanttDates(c.body);
    expect({
      start: dates?.start ?? null,
      due: dates?.end ?? null,
      depends: parseDependencies(c.body),
      progress: computeProgress(issue),
      estimate: estimateOf(issue),
    }).toEqual(c.read);
    const { text, marks } = splitAppMarks(c.body);
    expect([text, marks]).toEqual(c.split);
  });
});
