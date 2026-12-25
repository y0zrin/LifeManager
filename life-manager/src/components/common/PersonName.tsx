import { nick, nicknameOf } from "../../lib/nickname";

/** 人の名前。ニックネームがあれば、GitHub のユーザー名も小さく並べる（コメントの見出し・メンバーの一覧・@ の候補。#267） */
export function PersonName({ login }: { login: string }) {
  const name = nicknameOf(login);
  if (!name || name === login) return <>{login}</>;
  // 同じニックネームの人がいるときは、nick() がもうユーザー名を並べている
  if (nick(login) !== name) return <>{nick(login)}</>;
  return (
    <>
      {name}
      <span className="person-login">{login}</span>
    </>
  );
}
