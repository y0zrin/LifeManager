import { describe, expect, it } from "vitest";
import { buildPersonNotes, parsePersonNotes } from "./journalNotes";

// UT-71: 人のノートのファイルを、ノートと明日の予定に分ける・作る（4-43 #340・4-44 #341）
describe("parsePersonNotes・buildPersonNotes", () => {
  it("ノートだけ", () => {
    expect(parsePersonNotes("電車で考えた\r\n二行目\n")).toEqual({ note: "電車で考えた\n二行目", plan: [] });
    expect(buildPersonNotes("  電車で考えた\n", [])).toBe("電車で考えた");
  });

  it("予定だけ", () => {
    const body = buildPersonNotes("", [{ number: 12, title: "ジャンプ" }]);
    expect(body).toBe("## 明日の予定\n- [#12] ジャンプ");
    expect(parsePersonNotes(body)).toEqual({ note: "", plan: [{ number: 12, title: "ジャンプ" }] });
  });

  it("両方。書いて読むと元に戻る", () => {
    const plan = [
      { number: 12, title: "ジャンプ" },
      { number: 14, title: "効果音を入れる" },
    ];
    const body = buildPersonNotes("高さを下げた", plan);
    expect(body).toBe("高さを下げた\n\n## 明日の予定\n- [#12] ジャンプ\n- [#14] 効果音を入れる");
    expect(parsePersonNotes(body)).toEqual({ note: "高さを下げた", plan });
  });

  it("最後の「## 明日の予定」より下を予定にし、- [#N] でない行は予定にしない", () => {
    const body = "## 明日の予定\nノートの中の見出し\n\n## 明日の予定\n- [#3] 着地\nあとで考える\n- #4 番号だけ\n* [#5] 星の行\n- [#3] 同じもの";
    const parsed = parsePersonNotes(body);
    expect(parsed.note).toBe("## 明日の予定\nノートの中の見出し");
    expect(parsed.plan).toEqual([
      { number: 3, title: "着地" },
      { number: 5, title: "星の行" },
    ]);
  });
});
