// スマホのプルリクの詳細（#608）: 上に題と今の状態（見るだけ）、中に選んだタブの中身、下にタブと操作。
// レビュー・マージ・ほかの操作は、下から出る板で選ぶ。送る処理は PC と同じ（usePullSay・usePullMerge）
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useBackLayer } from "../../lib/back";
import { listSep, tr, trx } from "../../lib/i18n";
import { withMention } from "../../lib/mention";
import { nick } from "../../lib/nickname";
import { METHOD_LABELS, STATUS_LABELS, ago, pullStatus, type MergeMethod } from "../../lib/pulls";
import { MentionTextarea } from "../common/MentionTextarea";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { usePullMerge, type PullMergeArgs } from "../pulls/usePullMerge";
import { talkers, usePullSay, type SayKind } from "../pulls/usePullSay";
import { PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "./PhoneBar";

const METHOD_ICONS: Record<MergeMethod, string> = { merge: "🔀", squash: "🧩", rebase: "📏" };
const METHOD_NOTES: Record<MergeMethod, string | undefined> = { merge: undefined, squash: tr("コミットを 1 つにまとめる"), rebase: tr("まっすぐ並べる") };

/** 書く板: 題・送るボタン・書かないと送れないか */
const SAY: Record<SayKind, { title: string; go: string; must: boolean }> = {
  comment: { title: tr("コメントを書く"), go: tr("送信"), must: true },
  COMMENT: { title: tr("コメントを書く"), go: tr("送信"), must: true },
  APPROVE: { title: tr("承認"), go: tr("✔ 承認する"), must: false },
  REQUEST_CHANGES: { title: tr("修正の依頼"), go: tr("✖ 修正を依頼する"), must: true },
};

interface PhonePullProps<K extends string> extends PullMergeArgs {
  tabs: { key: K; label: string; mark?: ReactNode }[];
  tab: K;
  onTab: (key: K) => void;
  /** 選んだタブの中身。会話の「返事を書く」は reply を呼ぶ */
  children: (reply: (login: string) => void) => ReactNode;
  onBack: () => void;
  files: { count: number; added: number; deleted: number };
  failedChecks: number;
  /** 本文の Closes でつながる Issue（押すと開く）。なければ null */
  links: ReactNode;
  /** レビューをお願いした人（まだ返事がない）・お願いできる人・もうレビューした人 */
  waiting: string[];
  candidates: string[];
  reviewed: string[];
  onReviewers: (add: string[], remove: string[]) => Promise<boolean>;
  reviewerError: string | null;
  onOpenCheck: (url: string | null | undefined, fallback: string | null | undefined) => void;
  /** 題と本文の編集（書きかけは PullDetail が持つ） */
  editing: { title: string; body: string } | null;
  onEdit: (next: { title: string; body: string } | null) => void;
  onSaveEdit: () => Promise<boolean>;
  editError: string | null;
}

type Sheet = "review" | "reviewers" | "merge" | "more" | "edit" | "close" | { say: SayKind };

export function PhonePull<K extends string>({
  tabs, tab, onTab, children, onBack, files, failedChecks, links, waiting, candidates, reviewed, onReviewers, reviewerError, onOpenCheck,
  editing, onEdit, onSaveEdit, editError, ...args
}: PhonePullProps<K>) {
  const { owner, repo, pull, info, currentUser, closes, onChanged } = args;
  const m = usePullMerge(args);
  const say = usePullSay({ owner, repo, pull, onChanged });
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  // コメントを送った後、読み直した会話のいちばん下（送ったコメント）まで動かす
  const follow = useRef(false);
  const hide = () => setSheet(null);
  const pick = (run: () => void) => () => {
    setSheet(null);
    run();
  };

  useBackLayer(true, onBack);
  useLayoutEffect(() => {
    window.scrollTo(0, 0);
  }, [tab]);
  useEffect(() => {
    if (!follow.current) return;
    follow.current = false;
    window.scrollTo({ top: document.documentElement.scrollHeight });
  }, [pull.conversation.length]);

  function write(kind: SayKind) {
    setSheet({ say: kind });
  }
  function reply(login: string) {
    if (login.toLowerCase() !== currentUser.toLowerCase()) say.setBody((cur) => withMention(cur, login));
    write("comment");
    requestAnimationFrame(() => {
      const ta = composerRef.current;
      ta?.setSelectionRange(ta.value.length, ta.value.length);
    });
  }
  async function send(kind: SayKind) {
    follow.current = true;
    if (await say.send(kind)) {
      hide();
      onTab(tabs[0].key);
    } else follow.current = false;
  }

  const status = pullStatus(pull);
  const open = pull.state === "open";
  const canEdit = m.mine || m.canPush;
  const { approved, changes_requested } = pull.verdicts;
  const myTurn = open && waiting.includes(currentUser);
  const others = waiting.filter((w) => w !== currentUser);
  const writing = sheet && typeof sheet === "object" ? sheet.say : null;
  const oldBranch = pull.merged && pull.same_repo && m.canPush;

  return (
    <div className="content phone-page pr-ui pp">
      <div className="ph-panel pp-top">
        <h2>{pull.title}</h2>
        <div className="pp-meta">
          <span className={`pr-state s-${status}`}>{STATUS_LABELS[status]}</span>
          {approved.length > 0 && <span className="ok">{trx("✔ 承認 {length}", { length: approved.length })}</span>}
          {changes_requested.length > 0 && <span className="ng">{trx("✖ 修正の依頼 {length}", { length: changes_requested.length })}</span>}
          {failedChecks > 0 && <span className="ng">{trx("✖ チェック {failure}", { failure: failedChecks })}</span>}
          {open && m.status.conflict && !pull.draft && <span className="ng">{tr("⚠ 競合")}</span>}
          {myTurn && <span className="wait">⏳ {tr("あなたのレビュー待ち")}</span>}
          {open && others.length > 0 && <span>{tr("レビュー待ち（{join}）", { join: others.map(nick).join(listSep()) })}</span>}
        </div>
        <span className="pr-branch pp-branch">{pull.head} → {pull.base}</span>
        <div className="pp-sum">
          {trx("{who}・{commits} コミット・{files} ファイル <0>+{added}</0> <1>−{deleted}</1>", {
            who: pull.user ? nick(pull.user.login) : tr("だれか"), commits: pull.commits, files: files.count, added: files.added, deleted: files.deleted,
          }, [<span className="add" />, <span className="del" />])}
          {!pull.same_repo && ` ${tr("（フォーク {repo} から）", { repo: pull.head_repo ?? tr("（消されました）") })}`}
        </div>
        {links && <div className="pp-links"><span aria-hidden="true">🔗</span><span>{links}</span></div>}
        {pull.merged && (
          <div className="pp-sum">{trx("{ago}、{who} が <0>{head}</0> を <1>{base}</1> に入れました", { ago: ago(pull.merged_at), who: pull.merged_by ? nick(pull.merged_by.login) : tr("だれか"), head: pull.head, base: pull.base }, [<code />, <code />])}</div>
        )}
        {!pull.merged && !open && <div className="pp-sum">{trx("{ago}。変更は <0>{base}</0> に入っていません。", { ago: ago(pull.closed_at), base: pull.base }, [<code />])}</div>}
      </div>
      {sheet === null && (m.error || m.note || m.busy) && <p className={`m-note${m.error ? " err" : ""}`} role={m.error ? "alert" : "status"}>{m.error ?? m.note ?? m.busy}</p>}

      <div className="pp-body">{children(reply)}</div>

      <PhoneBar>
        <PhoneRow>
          <PhoneSeg label={tr("プルリクの詳細")} value={tab} onChange={onTab} items={tabs.map((t) => ({ key: t.key, label: <>{t.label}{t.mark}</> }))} />
        </PhoneRow>
        <PhoneRow>
          <PhoneBtn size="icon" aria-label={tr("戻る")} onClick={onBack}><span className="bottom-nav-back">‹</span></PhoneBtn>
          <PhoneBtn size="wide" className="pp-say" onClick={() => write("comment")}><span className="idm-say" aria-hidden="true">💬 </span><span className="phone-btn-text">{tr("コメント")}</span></PhoneBtn>
          {open && <PhoneBtn on={myTurn} onClick={() => setSheet("review")}>{tr("レビュー")}<span className="pp-up" aria-hidden="true">▴</span></PhoneBtn>}
          {open && <PhoneBtn onClick={() => setSheet("merge")}>{tr("マージ")}</PhoneBtn>}
          {oldBranch && pull.head_exists === true && <PhoneBtn disabled={m.busy !== null} onClick={() => void m.removeBranch()}>{tr("ブランチを消す")}</PhoneBtn>}
          {!pull.merged && !open && canEdit && pull.head_exists !== false && <PhoneBtn disabled={m.busy !== null} onClick={() => void m.reopen()}>{tr("開き直す")}</PhoneBtn>}
          <PhoneBtn size="icon" aria-label={tr("ほかの操作")} onClick={() => setSheet("more")}>⋯</PhoneBtn>
        </PhoneRow>
      </PhoneBar>

      <MobileSheet open={writing !== null} title={writing ? SAY[writing].title : ""} onClose={hide}
        footer={writing && (
          <button type="button" className="m-go" disabled={say.busy !== null || (SAY[writing].must && !say.body.trim())} onClick={() => void send(writing)}>
            {say.busy ? tr("送っています…") : SAY[writing].go}
          </button>
        )}>
        <div className="m-form">
          <MentionTextarea ref={composerRef} autoFocus={writing !== "APPROVE"} className="m-field" rows={4} value={say.body} first={talkers(pull)} aria-label={tr("コメントを書く")}
            placeholder={writing === "APPROVE" ? tr("ひとこと（なくてもよい）") : writing === "REQUEST_CHANGES" ? tr("直してほしいこと") : undefined} onText={say.setBody} />
          {say.error && <p className="m-note err" role="alert">{say.error}</p>}
        </div>
      </MobileSheet>

      <MobileSheet open={sheet === "review"} title={tr("レビュー")} onClose={hide}>
        <SheetOption icon="✅" disabled={m.mine} note={m.mine ? tr("自分のプルリクは承認できません") : undefined} onClick={() => write("APPROVE")}>{tr("承認する")}</SheetOption>
        <SheetOption icon="✏️" disabled={m.mine} onClick={() => write("REQUEST_CHANGES")}>{tr("修正を依頼する")}</SheetOption>
        <SheetOption icon="💬" onClick={() => write("comment")}>{tr("コメントだけ送る")}</SheetOption>
        {m.canPush && candidates.length + waiting.length > 0 && (
          <>
            <div className="m-sheet-line" />
            <SheetOption icon="👀" onClick={() => setSheet("reviewers")}>{tr("レビューをお願いする…")}</SheetOption>
          </>
        )}
      </MobileSheet>

      <MobileSheet open={sheet === "reviewers"} title={tr("レビューをお願いする")} onClose={hide}>
        {waiting.map((login) => (
          <SheetOption key={login} icon="⏳" on note={tr("お願いを取り消す")} onClick={async () => { if (await onReviewers([], [login])) hide(); }}>{nick(login)}</SheetOption>
        ))}
        {candidates.map((login) => (
          <SheetOption key={login} icon="👤" note={reviewed.includes(login) ? tr("もう一度お願いする") : undefined} onClick={async () => { if (await onReviewers([login], [])) hide(); }}>{nick(login)}</SheetOption>
        ))}
        {reviewerError && <p className="m-note err" role="alert">{reviewerError}</p>}
      </MobileSheet>

      <MobileSheet open={sheet === "merge"} title={tr("マージ")} onClose={hide}
        footer={
          pull.draft ? canEdit && (
            <button type="button" className="m-go" disabled={m.busy !== null} onClick={async () => { if (await m.ready()) hide(); }}>{m.busy ?? tr("レビューをお願いする（下書きをやめる）")}</button>
          ) : m.canPush && (pull.mergeable_state === "behind" ? (
            <button type="button" className="m-go" disabled={m.busy !== null} onClick={async () => { if (await m.updateBranch()) hide(); }}>{m.busy ?? tr("ブランチを更新する")}</button>
          ) : (
            <button type="button" className="m-go" disabled={m.blocked || m.busy !== null} onClick={async (e) => { if (await m.merge(e.currentTarget)) hide(); }}>{m.busy ?? tr("{base} にマージする", { base: pull.base })}</button>
          ))
        }>
        <div className={`pp-state tone-${m.status.tone}`}>
          <span aria-hidden="true">{m.status.icon}</span>
          <span>
            <b>{m.status.title}</b>
            <small>{m.status.conflict && !pull.draft ? tr("PC で競合を直して、コミットとプッシュをします。") : m.status.text}</small>
          </span>
        </div>
        {m.failedChecks.slice(0, 4).map((c) => (
          <SheetOption key={c.name} icon="✖" note={tr("ログを見る →")} onClick={pick(() => onOpenCheck(c.url, c.fallback))}>{c.name}</SheetOption>
        ))}
        {m.failedChecks.length === 0 && m.pendingChecks > 0 && <p className="m-note">{trx("● チェックが動いています（{pendingChecks}）", { pendingChecks: m.pendingChecks })}</p>}
        {m.canPush && !pull.draft && !m.status.conflict && (
          <>
            <div className="m-sheet-line" />
            {m.allowed.map((k) => (
              <SheetOption key={k} icon={METHOD_ICONS[k]} on={m.method === k} note={METHOD_NOTES[k]} onClick={() => m.setMethod(k)}>{METHOD_LABELS[k]}</SheetOption>
            ))}
            <div className="m-sheet-line" />
            {m.canDeleteBranch && (m.autoDelete ? (
              <p className="m-note">{trx("マージするとブランチ <0>{head}</0> は GitHub の設定で自動で消えます。", { head: pull.head }, [<code />])}</p>
            ) : (
              <SheetOption icon="🌿" on={m.deleteBranch} onClick={() => m.setDeleteBranch(!m.deleteBranch)}>{tr("マージしたら {head} を消す", { head: pull.head })}</SheetOption>
            ))}
            {closes.length > 0 && <p className="m-note">{tr("🔗 マージすると {issues} も閉じます（本文の Closes）", { issues: closes.map((n) => `#${n}`).join(tr("・")) })}</p>}
          </>
        )}
        {!m.canPush && info && <p className="m-note">{tr("マージできるのはこのリポジトリに書き込める人です。")}</p>}
        {m.error && <p className="m-note err" role="alert">{m.error}</p>}
      </MobileSheet>

      <MobileSheet open={sheet === "more"} title={pull.title} onClose={hide}>
        {canEdit && <SheetOption icon="✏️" onClick={() => { if (!editing) onEdit({ title: pull.title, body: pull.body }); setSheet("edit"); }}>{tr("題と本文を編集")}</SheetOption>}
        <SheetOption icon="🔄" onClick={pick(onChanged)}>{tr("読み直す")}</SheetOption>
        <SheetOption icon="🌐" onClick={pick(() => void openUrl(pull.html_url).catch(() => {}))}>{tr("GitHub で開く")}</SheetOption>
        {oldBranch && pull.head_exists === false && <SheetOption icon="↩" onClick={pick(() => void m.restoreBranch())}>{tr("ブランチを戻す")}</SheetOption>}
        {open && canEdit && (
          <>
            <div className="m-sheet-line" />
            <SheetOption icon="⊘" onClick={() => setSheet("close")}>{tr("マージせずに閉じる…")}</SheetOption>
          </>
        )}
      </MobileSheet>

      <MobileSheet open={sheet === "close"} title={tr("マージせずに閉じる")} onClose={hide}
        footer={<>
          <button type="button" className="m-sub" disabled={m.busy !== null} onClick={hide}>{tr("やめる")}</button>
          <button type="button" className="m-go" disabled={m.busy !== null} onClick={async () => { if (await m.close()) hide(); }}>{m.busy ?? tr("閉じる")}</button>
        </>}>
        <div className="m-form">
          <p className="m-text">{tr("あとで開き直せます。")}</p>
          {m.error && <p className="m-note err" role="alert">{m.error}</p>}
        </div>
      </MobileSheet>

      <MobileSheet open={sheet === "edit" && editing !== null} title={tr("題と本文を編集")} onClose={hide}
        footer={<>
          <button type="button" className="m-sub" onClick={() => { onEdit(null); hide(); }}>{tr("やめる")}</button>
          <button type="button" className="m-go" disabled={!editing?.title.trim()} onClick={async () => { if (await onSaveEdit()) hide(); }}>{tr("保存")}</button>
        </>}>
        {editing && (
          <div className="m-form">
            <input className="m-field" value={editing.title} aria-label={tr("題")} onChange={(e) => onEdit({ ...editing, title: e.target.value })} />
            <textarea className="m-field" rows={8} value={editing.body} aria-label={tr("本文")} onChange={(e) => onEdit({ ...editing, body: e.target.value })} />
            {editError && <p className="m-note err" role="alert">{editError}</p>}
          </div>
        )}
      </MobileSheet>
    </div>
  );
}
