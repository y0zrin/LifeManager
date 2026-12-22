// UT-44・UT-45・UT-64・UT-109・UT-114・UT-115（1.1 単体テスト仕様書）: 画面に出すラベルと、付けたラベルが付いたかの見分け（#268）。カードのラベルと状態の選択肢（#311）
import { describe, expect, it } from "vitest";
import { CARD_STATUS_TARGETS, GITHUB_DEFAULT_LABELS, cardLabels, hasUnlistedLabel, labelsApplied, labelsOnClose, labelsOnReopen, statusChoices, visibleLabels, writeDenied } from "./labels";

const label = (name: string) => ({ name, color: "ededed" });

describe("visibleLabels", () => {
  it("GitHub がはじめに作る 9 つだけを外す", () => {
    const all = [...GITHUB_DEFAULT_LABELS].map(label);
    expect(GITHUB_DEFAULT_LABELS.size).toBe(9);
    expect(visibleLabels(all)).toEqual([]);
  });

  it("チームが作ったラベルは、名前の頭に関わらず残す", () => {
    const shown = visibleLabels([label("種別:イシュー"), label("bug"), label("てててててててててｔ"), label("UI"), label("分野:仕事")]);
    expect(shown.map((l) => l.name)).toEqual(["種別:イシュー", "てててててててててｔ", "UI", "分野:仕事"]);
  });
});

describe("labelsApplied", () => {
  it("並びが違っても、同じラベルなら付いている", () => {
    expect(labelsApplied(["優先:高", "状態:進行中"], [label("状態:進行中"), label("優先:高")])).toBe(true);
    expect(labelsApplied([], [])).toBe(true);
  });

  it("足りない・多いときは付いていない（GitHub が変更を捨てたとき）", () => {
    expect(labelsApplied(["状態:進行中"], [label("状態:未整理")])).toBe(false);
    expect(labelsApplied(["状態:進行中", "優先:高"], [label("状態:進行中")])).toBe(false);
    expect(labelsApplied([], [label("状態:未整理")])).toBe(false);
  });
});

describe("writeDenied", () => {
  it("書き込む権限がなくて断られた 403 は、そうだとする（GitHub App とトークンのどちらも）", () => {
    expect(writeDenied('HTTP 403 Forbidden: {"message":"Resource not accessible by integration","status":"403"}')).toBe(true);
    expect(writeDenied(new Error('HTTP 403 Forbidden: {"message":"Resource not accessible by personal access token"}'))).toBe(true);
  });

  it("レート制限の 403 と、403 でないエラーは、ちがうとする", () => {
    expect(writeDenied('HTTP 403 Forbidden: {"message":"API rate limit exceeded for user ID 1."}')).toBe(false);
    expect(writeDenied('HTTP 403 Forbidden: {"message":"You have triggered an abuse detection mechanism."}')).toBe(false);
    expect(writeDenied("HTTP 404 Not Found")).toBe(false);
    expect(writeDenied("HTTP 401 Unauthorized")).toBe(false);
    expect(writeDenied("error sending request")).toBe(false);
  });
});

describe("cardLabels", () => {
  const all = [label("種別:イシュー"), label("状態:進行中"), label("見積:3pt"), label("優先:高"), label("セクション:デザイナー"), label("UI")];

  it("見積と「種別:イシュー」を外し、ほかは並びのまま残す", () => {
    expect(cardLabels(all, false).map((l) => l.name)).toEqual(["状態:進行中", "優先:高", "セクション:デザイナー", "UI"]);
  });

  it("ほかの種別（メモ・バグ）は残す", () => {
    expect(cardLabels([label("種別:メモ"), label("種別:バグ")], false).map((l) => l.name)).toEqual(["種別:メモ", "種別:バグ"]);
  });

  it("hideStatus のときだけ状態を外す", () => {
    expect(cardLabels(all, true).map((l) => l.name)).toEqual(["優先:高", "セクション:デザイナー", "UI"]);
  });
});

describe("hasUnlistedLabel", () => {
  it("付けたときに新しく作られたラベルがあるときだけ、一覧を読み直す", () => {
    const listed = [label("種別:メモ"), label("状態:進行中")];
    expect(hasUnlistedLabel(listed, [label("状態:進行中")])).toBe(false);
    expect(hasUnlistedLabel(listed, [label("種別:メモ"), label("状態:未整理")])).toBe(true);
    expect(hasUnlistedLabel(listed, [])).toBe(false);
    expect(hasUnlistedLabel([], [label("状態:未整理")])).toBe(true);
  });
});

describe("labelsOnClose・labelsOnReopen", () => {
  it("閉じるときは、状態だけを外す。状態がなければラベルは送らない", () => {
    expect(labelsOnClose(["種別:バグ", "状態:進行中", "優先:高"])).toEqual({ labels: ["種別:バグ", "優先:高"], status: ["状態:進行中"] });
    expect(labelsOnClose(["状態:進行中"])).toEqual({ labels: [], status: ["状態:進行中"] });
    expect(labelsOnClose(["種別:バグ"])).toEqual({ labels: null, status: [] });
  });

  it("開き直すと未整理。前に閉じて状態が残っているものは、そのまま", () => {
    expect(labelsOnReopen(["種別:バグ"])).toEqual(["種別:バグ", "状態:未整理"]);
    expect(labelsOnReopen(["種別:バグ", "状態:進行中"])).toBeNull();
  });

  it("元に戻すと、閉じる前の状態。はじめから状態がなければ、付けない", () => {
    expect(labelsOnReopen(["種別:バグ"], ["状態:進行中"])).toEqual(["種別:バグ", "状態:進行中"]);
    expect(labelsOnReopen(["種別:バグ"], [])).toBeNull();
  });
});

describe("statusChoices", () => {
  it("今の状態が移れる 4 つにあれば、4 つだけ", () => {
    expect(statusChoices("状態:進行中")).toEqual(CARD_STATUS_TARGETS.map((value) => ({ value, disabled: false })));
  });

  it("移れる状態にないとき（未着手）は、その状態を選べない形で先頭に足す", () => {
    const choices = statusChoices("状態:未着手");
    expect(choices[0]).toEqual({ value: "状態:未着手", disabled: true });
    expect(choices.slice(1).map((c) => c.value)).toEqual([...CARD_STATUS_TARGETS]);
    expect(choices.slice(1).every((c) => !c.disabled)).toBe(true);
  });

  it("状態がないときは、空の選択肢を選べない形で先頭に足す", () => {
    expect(statusChoices("")[0]).toEqual({ value: "", disabled: true });
    expect(statusChoices("")).toHaveLength(5);
  });
});
