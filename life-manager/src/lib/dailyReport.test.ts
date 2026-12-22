import { describe, expect, it } from "vitest";
import { buildDailyReport, journalHtml, mailtoUrl, parseJournal, personJournal } from "./dailyReport";

const MD = [
  "# 2026-10-02 (金)",
  "",
  "## ノート",
  "ジャンプの高さを決めた。明日は着地の判定。",
  "",
  "## 完了",
  "- [#12] プレイヤーのジャンプを作る (セクション:プログラマー)",
  "- [#15] 当たり判定がずれる",
  "",
  "## メモ",
  "- [#20] 二段ジャンプを試したい",
  "",
  "## 統計",
  "- 完了: 2",
  "- 作成: 1",
  "- 進行中: 2",
  "",
].join("\n");

describe("dailyReport", () => {
  // UT-49: 日付・人・ノート・終えたタスク・作ったメモ・進行中の数が、決めた形の文になる。ないものは行を出さない
  it("builds the report in the decided form", () => {
    const report = buildDailyReport({ date: "2026-10-02", user: "y0zrin", ...parseJournal(MD) });
    expect(report).toBe(
      [
        "【日報】2026-10-02（金） y0zrin",
        "ノート: ジャンプの高さを決めた。明日は着地の判定。",
        "終えたタスク: #12 プレイヤーのジャンプを作る、#15 当たり判定がずれる",
        "作ったメモ: #20 二段ジャンプを試したい",
        "進行中: 2 件",
      ].join("\n"),
    );
  });

  it("leaves out what is missing", () => {
    const empty = "# 2026-10-03 (土)\n\n## 完了\n- なし\n\n## メモ\n- なし\n\n## 統計\n- 完了: 0\n- 作成: 0\n- 進行中: 0\n";
    expect(buildDailyReport({ date: "2026-10-03", user: "y0zrin", ...parseJournal(empty) })).toBe("【日報】2026-10-03（土） y0zrin");
    // ノートが何行かあるときは、見出しの次の行から
    const parts = { ...parseJournal(empty), notes: "一行目\n二行目" };
    expect(buildDailyReport({ date: "2026-10-03", user: "y0zrin", ...parts })).toBe("【日報】2026-10-03（土） y0zrin\nノート:\n一行目\n二行目");
  });

  // UT-49（4-44 #341・4-45 #345）: 人の日誌は、ノート・明日の予定・完了・メモ・統計の順。日報の最後の行は明日の予定
  it("builds a person's journal and its report", () => {
    const md = personJournal({
      date: "2026-10-02",
      user: "y0zrin",
      notes: "書いた\r\n",
      plan: [
        { number: 14, title: "効果音" },
        { number: 15, title: "当たり判定がずれる" },
      ],
      done: [{ number: 12, title: "ジャンプ" }],
      memos: [],
      inProgress: 2,
    });
    expect(md).toBe(
      ["# 2026-10-02（金） y0zrin", "", "## ノート", "書いた", "", "## 明日の予定", "- [#14] 効果音", "- [#15] 当たり判定がずれる", "", "## 完了", "- [#12] ジャンプ", "", "## メモ", "- なし", "", "## 統計", "- 完了: 1", "- 進行中: 2", ""].join("\n"),
    );
    expect(buildDailyReport({ date: "2026-10-02", user: "y0zrin", ...parseJournal(md) })).toBe(
      ["【日報】2026-10-02（金） y0zrin", "ノート: 書いた", "終えたタスク: #12 ジャンプ", "進行中: 2 件", "明日の予定: #14 効果音、#15 当たり判定がずれる"].join("\n"),
    );
    // ノートと予定がなければ、その節を出さない
    const empty = personJournal({ date: "2026-10-03", user: "", notes: " ", plan: [], done: [], memos: [], inProgress: 0 });
    expect(empty).toBe("# 2026-10-03（土）\n\n## 完了\n- なし\n\n## メモ\n- なし\n\n## 統計\n- 完了: 0\n- 進行中: 0\n");
    expect(buildDailyReport({ date: "2026-10-03", user: "y0zrin", ...parseJournal(empty) })).toBe("【日報】2026-10-03（土） y0zrin");
    // メモがあるとき。ノートと予定はない
    // UT-119（7-29 #462）: 重複・予定なしで閉じたタスクは、題の後ろに書く（日報の文にも残る）
    const closedOnly = personJournal({ date: "2026-10-02", user: "", notes: "", plan: [], done: [{ number: 5, title: "音", state_reason: "duplicate" }, { number: 6, title: "絵", state_reason: "completed" }], memos: [], inProgress: 0 });
    expect(parseJournal(closedOnly).closed).toEqual(["#5 音（重複）", "#6 絵"]);
    const withMemo = personJournal({ date: "2026-10-02", user: "y0zrin", notes: "", plan: [], done: [{ number: 12, title: "ジャンプ" }], memos: [{ number: 20, title: "二段ジャンプ" }], inProgress: 1 });
    expect(withMemo).toContain("## メモ\n- [#20] 二段ジャンプ\n");
    expect(withMemo).not.toContain("## ノート");
    expect(withMemo).not.toContain("## 明日の予定");
    expect(buildDailyReport({ date: "2026-10-02", user: "y0zrin", ...parseJournal(withMemo) })).toBe(
      ["【日報】2026-10-02（金） y0zrin", "終えたタスク: #12 ジャンプ", "作ったメモ: #20 二段ジャンプ", "進行中: 1 件"].join("\n"),
    );
  });

  it("keeps a title that ends in parentheses", () => {
    expect(parseJournal("## 完了\n- [#3] 敵 (仮)\n").closed).toEqual(["#3 敵 (仮)"]);
  });

  it("opens the mail app with the first line as the subject and cuts a long body", () => {
    const report = buildDailyReport({ date: "2026-10-02", user: "y0zrin", ...parseJournal(MD) });
    const url = mailtoUrl(report);
    expect(url.startsWith(`mailto:?subject=${encodeURIComponent("【日報】2026-10-02（金） y0zrin")}&body=`)).toBe(true);
    expect(decodeURIComponent(url.split("&body=")[1])).toContain("ノート: ジャンプの高さを決めた。明日は着地の判定。\r\n終えたタスク");
    const long = mailtoUrl(`件名\n${"あ".repeat(2000)}`, 500);
    expect(long.length).toBeLessThanOrEqual(500);
    expect(decodeURIComponent(long).endsWith("…")).toBe(true);
  });

  it("prints the journal as escaped HTML", () => {
    const html = journalHtml("# 2026-10-02 (金)\n\n## 完了\n- [#1] <b>太字</b>\n- [#2] 次\n\n## メモ\nふつうの行", "2026-10-02");
    expect(html).toContain("<title>日誌_2026-10-02</title>");
    expect(html).toContain("<h1>2026-10-02 (金)</h1><h2>完了</h2><ul><li>[#1] &lt;b&gt;太字&lt;/b&gt;</li><li>[#2] 次</li></ul><h2>メモ</h2><p>ふつうの行</p>");
  });
});
