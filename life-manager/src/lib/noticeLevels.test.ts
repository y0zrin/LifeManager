import { describe, expect, it } from "vitest";
import { levelOf, TASK_EVENTS, TEAM_EVENTS, withLevel } from "./noticeLevels";
import type { EventNotificationConfig } from "./types";

const saved = (events: EventNotificationConfig["events"], enabled = true): EventNotificationConfig => ({ enabled, os_for_own_actions: false, events });

describe("Discord に送るイベントの設定（#587）", () => {
  it("設定がなければ既定（全員を呼ぶのは 🆘 助けて）", () => {
    const all = [...TASK_EVENTS, ...TEAM_EVENTS];
    expect(all.filter((e) => levelOf(null, e) === "everyone")).toEqual(["help_asked"]);
    expect(all.filter((e) => levelOf(null, e) === "off")).toEqual(["issue_promoted", "todo_toggled", "issue_updated"]);
  });

  it("前のバージョンで保存した設定を読む", () => {
    const old = saved({
      issue_created: { enabled: true, channels: ["os", "discord"] },
      issue_closed: { enabled: false, channels: ["discord"] },
      issue_updated: { enabled: true, channels: ["discord"] },
      comment_added: { enabled: true, channels: ["os"] },
    });
    expect(levelOf(old, "issue_created")).toBe("on");
    expect(levelOf(old, "issue_closed")).toBe("off");
    expect(levelOf(old, "issue_updated")).toBe("on");
    expect(levelOf(old, "comment_added")).toBe("off");
    // 前のバージョンにないイベントは既定
    expect(levelOf(old, "pull")).toBe("on");
    // 全部を止めていたチームには、新しいイベントも送らない
    expect(levelOf(saved(old.events, false), "help_asked")).toBe("off");
  });

  it("1 つだけ変え、ほかは今の動きのまま書く", () => {
    const next = withLevel(saved({ issue_created: { enabled: true, channels: ["discord"] } }, false), "help_asked", "everyone");
    expect(next.enabled).toBe(true);
    expect(next.events.help_asked).toEqual({ enabled: true, channels: ["discord", "everyone"] });
    expect([...TASK_EVENTS, ...TEAM_EVENTS].filter((e) => levelOf(next, e) !== "off")).toEqual(["help_asked"]);
    expect(withLevel(null, "issue_closed", "off").events.issue_closed).toEqual({ enabled: false, channels: ["discord"] });
  });

  it("知らないイベントの設定は残す", () => {
    const later = { enabled: true, channels: ["discord"] };
    expect(withLevel(saved({ later }), "release", "off").events.later).toEqual(later);
  });
});
