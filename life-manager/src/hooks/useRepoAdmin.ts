// リポジトリの持ち主（管理者）か。GitHub のブランチを消す・ラベルを作る／変える／消すのは、アプリでは持ち主に限る
import { useEffect, useState } from "react";
import { isLocalProject } from "../lib/project";
import { pullRepoInfo } from "../lib/pulls";

/**
 * 自分のアカウントのリポジトリなら、すぐに true。ほかは GitHub の権限を読んでから決める（読めるまで・読めないときは false）。
 * ローカルのプロジェクトは自分だけのものなので true
 */
export function useRepoAdmin(owner: string, repo: string, login: string): boolean {
  const mine = isLocalProject(owner) || (login !== "" && owner.toLowerCase() === login.toLowerCase());
  const [admin, setAdmin] = useState(false);
  useEffect(() => {
    let alive = true;
    setAdmin(false);
    if (mine) return;
    pullRepoInfo(owner, repo)
      .then((info) => alive && setAdmin(!!info.is_admin))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [owner, repo, mine]);
  return mine || admin;
}
