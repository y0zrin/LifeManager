// まだ git でない作品のフォルダ（ローカルのプロジェクトを、git init を「あとで」にして作ったとき）。
// 作業をする・ブランチ・全体図で、git の英語のエラーの代わりに出し、ここから git init する（7-3 #415）
import { tr, trx } from "../../lib/i18n";
import * as gitApi from "../../lib/git";
import type { GitState } from "../../hooks/useGit";

export function NotGitFolder({ folder, git }: { folder: string; git: GitState }) {
  return (
    <div className="work-setup">
      <h2>{tr("このフォルダは、まだ git で記録されていません")}</h2>
      <p>
        <code>{folder}</code>
      </p>
      <div className="cmd-preview">{trx("<0>実行するコマンド</0><1>{command}</1>", { command: "git init -b main" }, [<span />, <code />])}</div>
      <button
        type="button"
        className="btn-primary btn-sm"
        disabled={git.busy !== null}
        onClick={() => void git.exec(tr("git init しています"), (p) => gitApi.initRepo(p), tr("git init しました"))}
      >
        {tr("git init する")}
      </button>
    </div>
  );
}
