import { describe, expect, it } from "vitest";
import { labelInk } from "./labelInk";

describe("ラベルの字の色（#604）", () => {
  it("濃い赤や紫は白、黄色や薄い青は黒", () => {
    expect(["b60205", "5319e7", "0e8a16", "1d76db", "000000"].map(labelInk)).toEqual(["#fff", "#fff", "#fff", "#fff", "#fff"]);
    expect(["fbca04", "c5def5", "ffffff", "39c5cf"].map(labelInk)).toEqual(["#000", "#000", "#000", "#000"]);
  });
});
