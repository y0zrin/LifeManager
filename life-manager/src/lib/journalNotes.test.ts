import { describe, expect, it } from "vitest";
import { buildPersonNotes, latestPlans, parsePersonNotes, planDays, type PersonNotes } from "./journalNotes";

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

  it("予定の節は次の見出しで終わり、そこから下はノートに残る（書き直しても消えない）", () => {
    const body = "### hanako\n\n音を作った\n\n## 明日の予定\n- [#3] 着地\n\n### 山田 花\n\n絵を描いた";
    const parsed = parsePersonNotes(body);
    expect(parsed.plan).toEqual([{ number: 3, title: "着地" }]);
    expect(parsed.note).toBe("### hanako\n\n音を作った\n\n### 山田 花\n\n絵を描いた");
    expect(parsePersonNotes(buildPersonNotes(parsed.note, parsed.plan))).toEqual(parsed);
  });
});

// UT-73: 前の 7 日で、予定のある最後の日のもの（4-44 #341）
describe("latestPlans", () => {
  const plan = (n: number) => `ノート\n\n## 明日の予定\n- [#${n}] 課題${n}`;
  const days: Record<string, PersonNotes[]> = {
    "2026-12-15": [{ person: "taro", body: "予定なし" }],
    "2026-12-14": [
      { person: "hana", body: plan(12) },
      { person: "taro", body: plan(14) },
    ],
    "2026-12-13": [{ person: "ken", body: plan(13) }],
    "2026-12-08": [{ person: "ken", body: plan(8) }],
  };
  const notesOf = (d: string) => days[d];

  it("予定のない日は飛ばし、予定のある最後の日の全員の予定を返す", () => {
    expect(latestPlans("2026-12-16", notesOf)).toEqual({
      date: "2026-12-14",
      people: [
        { person: "hana", plan: [{ number: 12, title: "課題12" }] },
        { person: "taro", plan: [{ number: 14, title: "課題14" }] },
      ],
    });
  });

  it("8 日より前のものは返さない", () => {
    expect(planDays("2026-12-16")).toEqual(["2026-12-15", "2026-12-14", "2026-12-13", "2026-12-12", "2026-12-11", "2026-12-10", "2026-12-09"]);
    expect(latestPlans("2026-12-21", notesOf)).toEqual({ date: "2026-12-14", people: expect.any(Array) });
    expect(latestPlans("2026-12-16", (d) => (d === "2026-12-08" ? days[d] : undefined))).toBeNull();
    expect(latestPlans("2026-12-15", (d) => (d === "2026-12-08" ? days[d] : undefined))).toEqual({ date: "2026-12-08", people: [{ person: "ken", plan: [{ number: 8, title: "課題8" }] }] });
  });

  it("月をまたぐ", () => {
    expect(planDays("2027-01-02", 3)).toEqual(["2027-01-01", "2026-12-31", "2026-12-30"]);
  });
});
