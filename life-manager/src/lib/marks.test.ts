import { describe, expect, it } from "vitest";
import journal from "./fixtures/journal.json";
import cases from "./fixtures/marks.json";
import { splitAppMarks } from "./bodyMarks";
import { buildDailyReport, parseJournal, personJournal } from "./dailyReport";
import { estimateOf } from "./estimate";
import { computeProgress, parseDependencies, parseGanttDates } from "./ganttParser";
import { buildPersonNotes, parsePersonNotes } from "./journalNotes";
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

// UT-140（1.1 単体テスト仕様書）: 日誌のノートと日報を、画面とコマンドで同じ形にする（変更 23）。コマンドの側は src-tauri/src/cli/notes.rs
describe("日誌のノートと日報", () => {
  it.each(journal.notes)("$name", (c) => {
    const read = parsePersonNotes(c.body);
    expect(read).toEqual({ note: c.note, plan: c.plan });
    expect(buildPersonNotes(read.note, read.plan)).toBe(c.built);
  });
  it.each(journal.days)("$name", (c) => {
    const md = personJournal(c.input);
    expect(md.split("\n")).toEqual(c.journal);
    expect(buildDailyReport({ date: c.input.date, user: c.input.user, ...parseJournal(md) }).split("\n")).toEqual(c.report);
  });
});
