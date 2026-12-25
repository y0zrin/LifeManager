import { describe, expect, it } from "vitest";
import { cleanDiscordId, discordIdOf, idsToCall } from "./discordIds";

const hana = "223456789012345678";
const ken = "323456789012345678";
const ids = { "suzuki-hana": hana, "Tanaka-Ken": ken };

describe("Discord の ID（#589）", () => {
  it("数字だけの ID と、<@ID> の形を読む", () => {
    expect(cleanDiscordId(` ${hana}\n`)).toBe(hana);
    expect(cleanDiscordId(`<@${hana}>`)).toBe(hana);
    for (const bad of ["", "はな", "1234567890123456", "123456789012345678901", "@everyone", `${hana} ${ken}`]) expect(cleanDiscordId(bad)).toBe("");
  });

  it("登録している人だけを、1 回ずつ呼ぶ。自分は呼ばない", () => {
    expect(discordIdOf(ids, "tanaka-ken")).toBe(ken);
    expect(idsToCall(ids, ["suzuki-hana", "sato-taro", "TANAKA-ken", "Suzuki-Hana"], "x")).toEqual([hana, ken]);
    expect(idsToCall(ids, ["suzuki-hana"], "Suzuki-Hana")).toEqual([]);
  });
});
