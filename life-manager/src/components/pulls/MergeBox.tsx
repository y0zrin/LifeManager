import { METHOD_LABELS, ago, methodHelp } from "../../lib/pulls";
import { tr, trx, listSep } from "../../lib/i18n";
import { nick } from "../../lib/nickname";
import { usePullMerge, type PullMergeArgs } from "./usePullMerge";

interface MergeBoxProps extends PullMergeArgs {
  /** 競合を、この PC の作業フォルダで直す（作業フォルダがあるときだけ） */
  onFixLocally?: () => void;
  onOpenCheck: (url: string | null | undefined, fallback: string | null | undefined) => void;
}

/** マージの箱（会話のいちばん下）。マージできるか・レビューの判断・マージの仕方・閉じる。マージしたあとは、ブランチの片づけ */
export function MergeBox({ onFixLocally, onOpenCheck, ...args }: MergeBoxProps) {
  const { pull, info, closes } = args;
  const m = usePullMerge(args);
  const { busy, error, note, canPush, mine, confirming, setConfirming, status, failedChecks, pendingChecks } = m;

  // --- マージしたあと・閉じたあと ---

  if (pull.merged) {
    return (
      <div className="mb mb--merged">
        <div className="mb-status">
          <span className="mb-icon" aria-hidden="true">🟣</span>
          <div>
            <b>{tr("マージしました")}</b>
            <div className="muted">
              {trx("{ago}、{who} が <0>{head}</0> を <1>{base}</1> に入れました", { ago: ago(pull.merged_at), who: pull.merged_by ? nick(pull.merged_by.login) : tr("だれか"), head: pull.head, base: pull.base }, [<code />, <code />])}
              {pull.merge_commit_sha && trx("（<0>{sha}</0>）", { sha: pull.merge_commit_sha.slice(0, 7) }, [<code />])}
            </div>
          </div>
        </div>
        {pull.same_repo && pull.head_exists === true && (
          <div className="mb-row">
            <span>{trx("ブランチ <0>{head}</0> は GitHub に残っています。もう使わなければ、消して片づけます。", { head: pull.head }, [<code />])}</span>
            {canPush && (
              <button type="button" className="btn-sm" disabled={busy !== null} onClick={m.removeBranch}>
                {tr("ブランチを消す")}
              </button>
            )}
          </div>
        )}
        {pull.same_repo && pull.head_exists === false && (
          <div className="mb-row">
            <span className="muted">{trx("ブランチ <0>{head}</0> は GitHub から消してあります。", { head: pull.head }, [<code />])}</span>
            {canPush && (
              <button type="button" className="btn-sm" disabled={busy !== null} onClick={m.restoreBranch}>
                {tr("ブランチを戻す")}
              </button>
            )}
          </div>
        )}
        {busy && <p className="muted">{busy}</p>}
        {note && <p className="mb-note">{note}</p>}
        {error && <p className="git-dialog-error">{error}</p>}
      </div>
    );
  }

  if (pull.state === "closed") {
    return (
      <div className="mb mb--closed">
        <div className="mb-status">
          <span className="mb-icon" aria-hidden="true">🔴</span>
          <div>
            <b>{tr("マージせずに閉じました")}</b>
            <div className="muted">{trx("{ago}。変更は <0>{base}</0> に入っていません。", { ago: ago(pull.closed_at), base: pull.base }, [<code />])}</div>
          </div>
        </div>
        {(canPush || mine) && pull.head_exists !== false && (
          <div className="mb-row">
            <span className="grow" />
            <button type="button" className="btn-sm" disabled={busy !== null} onClick={m.reopen}>
              {tr("開き直す")}
            </button>
          </div>
        )}
        {pull.head_exists === false && <p className="muted">{trx("ブランチ <0>{head}</0> が消されているので、開き直すには先にブランチを戻します。", { head: pull.head }, [<code />])}</p>}
        {error && <p className="git-dialog-error">{error}</p>}
      </div>
    );
  }

  // --- 開いている ---

  const { approved, changes_requested } = pull.verdicts;
  const waiting = pull.requested_reviewers.map((p) => p.login);
  const state = pull.mergeable_state;

  return (
    <div className="mb" id="merge-box">
      <div className="mb-reviews">
        {approved.length > 0 && <span className="ok">{trx("✔ 承認: {join}", { join: approved.map(nick).join(listSep()) })}</span>}
        {changes_requested.length > 0 && <span className="ng">{trx("✖ 修正の依頼: {join}", { join: changes_requested.map(nick).join(listSep()) })}</span>}
        {approved.length === 0 && changes_requested.length === 0 && (
          <span className="muted">
            {waiting.length > 0
              ? tr("レビューを待っています（{join}）", { join: waiting.map(nick).join(listSep()) })
              : tr("まだ誰もレビューしていません")}
          </span>
        )}
      </div>
      <div className={`mb-status tone-${status.tone}`}>
        <span className="mb-icon" aria-hidden="true">{status.icon}</span>
        <div>
          <b>{status.title}</b>
          <div className="muted">{status.text}</div>
        </div>
      </div>
      {failedChecks.length > 0 && (
        <div className="mb-checks">
          <b className="ng">{tr("⚠ 失敗したチェックがあります")}</b>
          {failedChecks.slice(0, 4).map((c) => (
            <span key={c.name} className="mb-check-item">
              ✖ {c.name}
              <button type="button" className="btn-sm" onClick={() => onOpenCheck(c.url, c.fallback)}>
                {tr("ログを見る →")}
              </button>
            </span>
          ))}
          <span className="muted">
            {state === "blocked" ? tr("保護ルールでチェックの成功が必要です。直すまでマージできません。") : tr("マージはできますが、先に直しておきましょう。")}
          </span>
        </div>
      )}
      {failedChecks.length === 0 && pendingChecks > 0 && <p className="mb-pending">{trx("● チェックが動いています（{pendingChecks}）", { pendingChecks })}</p>}
      {status.conflict && onFixLocally && (
        <div className="mb-row">
          <span className="grow" />
          <button type="button" className="btn-sm" onClick={onFixLocally}>
            {tr("この PC で直す")}
          </button>
        </div>
      )}
      {state === "behind" && canPush && (
        <div className="mb-row">
          <span className="grow" />
          <button
            type="button"
            className="btn-sm"
            disabled={busy !== null}
            onClick={m.updateBranch}
          >
            {tr("ブランチを更新する")}
          </button>
        </div>
      )}
      {pull.draft && (canPush || mine) && (
        <div className="mb-row">
          <span className="grow" />
          <button type="button" className="btn-sm primary" disabled={busy !== null} onClick={m.ready}>
            {tr("レビューをお願いする（下書きをやめる）")}
          </button>
        </div>
      )}

      {canPush && !pull.draft && (
        <div className="mb-merge">
          <div className="mb-methods" role="radiogroup" aria-label={tr("マージの仕方")}>
            {m.allowed.map((k) => {
              const help = methodHelp(k, pull.head, pull.base);
              return (
                <label key={k} className={`mb-method${m.method === k ? " on" : ""}`} title={tr("{text}。手元でするなら {command}", { text: help.text, command: help.command })}>
                  <input type="radio" name="merge-method" checked={m.method === k} onChange={() => m.setMethod(k)} />
                  {METHOD_LABELS[k]}
                </label>
              );
            })}
          </div>
          {m.canDeleteBranch &&
            (m.autoDelete ? (
              <p className="muted">{trx("マージするとブランチ <0>{head}</0> は GitHub の設定で自動で消えます。", { head: pull.head }, [<code />])}</p>
            ) : (
              <label className="mb-check">
                <input type="checkbox" checked={m.deleteBranch} onChange={(e) => m.setDeleteBranch(e.target.checked)} />
                {trx("マージしたら GitHub のブランチ <0>{head}</0> を消す（あとで戻せます）", { head: pull.head }, [<code />])}
              </label>
            ))}
          {closes.length > 0 && <p className="mb-closes">{tr("🔗 マージすると {issues} も閉じます（本文の Closes）", { issues: closes.map((n) => `#${n}`).join(tr("・")) })}</p>}
          <div className="mb-actions">
            {confirming === "merge" ? (
              <>
                <span className="mb-confirm">
                  {trx("<0>{head}</0> を <1>{base}</1> に入れます（{METHOD_LABELS}）。よいですか？", { head: pull.head, base: pull.base, METHOD_LABELS: METHOD_LABELS[m.method] }, [<code />, <code />])}
                </span>
                <button type="button" className="btn-sm" disabled={busy !== null} onClick={() => setConfirming(null)}>
                  {tr("やめる")}
                </button>
                <button type="button" className="btn-sm merge" disabled={busy !== null} onClick={(e) => void m.merge(e.currentTarget)}>
                  {busy ?? tr("マージする")}
                </button>
              </>
            ) : (
              <>
                <span className="grow" />
                <button
                  type="button"
                  className="btn-sm merge"
                  disabled={m.blocked || busy !== null}
                  title={m.blocked ? tr("今はマージできません（上の説明を見てください）") : undefined}
                  onClick={() => setConfirming("merge")}
                >
                  {tr("マージする…")}
                </button>
              </>
            )}
          </div>
        </div>
      )}
      {!canPush && info && <p className="muted">{tr("マージできるのはこのリポジトリに書き込める人です。")}</p>}

      {(canPush || mine) && (
        <div className="mb-close">
          {confirming === "close" ? (
            <>
              <span>{tr("マージせずに閉じます（あとで開き直せます）。よいですか？")}</span>
              <button type="button" className="btn-sm" onClick={() => setConfirming(null)}>
                {tr("やめる")}
              </button>
              <button type="button" className="btn-sm danger" disabled={busy !== null} onClick={m.close}>
                {tr("閉じる")}
              </button>
            </>
          ) : (
            <button type="button" className="link-button" onClick={() => setConfirming("close")}>
              {tr("マージせずに閉じる…")}
            </button>
          )}
        </div>
      )}
      {busy && confirming === null && <p className="muted">{busy}</p>}
      {note && <p className="mb-note">{note}</p>}
      {error && <p className="git-dialog-error">{error}</p>}
    </div>
  );
}
