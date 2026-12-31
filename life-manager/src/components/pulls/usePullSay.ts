import { useState } from "react";
import { commentPull, reviewPull, type PullDetail, type ReviewEvent } from "../../lib/pulls";
import { notifyPullComment, notifyReviewed } from "../../lib/eventNotice";

export type SayKind = "comment" | ReviewEvent;

/** コメントとレビューを書く・送る（PC は会話の下の欄、スマホは下から出る板） */
export function usePullSay({ owner, repo, pull, onChanged }: { owner: string; repo: string; pull: PullDetail; onChanged: () => void }) {
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState<SayKind | null>(null);
  const [error, setError] = useState<string | null>(null);

  /** 送れたら true（書いた文は、送れた時だけ消す） */
  async function send(kind: SayKind): Promise<boolean> {
    setBusy(kind);
    setError(null);
    try {
      if (kind === "comment") {
        await commentPull(owner, repo, pull.number, body);
        notifyPullComment(owner, repo, pull, body);
      } else {
        await reviewPull(owner, repo, pull.number, kind, body);
        notifyReviewed(owner, repo, pull, kind, body);
      }
      setBody("");
      onChanged();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(null);
    }
  }

  return { body, setBody, busy, error, send };
}

/** @ の候補で先に並べる人: 会話の新しい順と、作った人 */
export function talkers(pull: PullDetail): string[] {
  return [...[...pull.conversation].reverse().map((e) => e.actor?.login ?? ""), pull.user?.login ?? ""].filter(Boolean);
}
