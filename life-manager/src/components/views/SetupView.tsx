import { useCallback, useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { GitHubLogin } from "../common/GitHubLogin";
import { TokenEntry } from "../common/TokenEntry";
import { TokenReportView } from "../common/TokenReportView";
import { RepoAccess } from "../common/RepoAccess";
import { CreateRepoFlow } from "../common/CreateRepoFlow";
import {
  APP_AUTHORIZATIONS_PAGE, authClientId, authInstallUrl, checkToken, expiryOf, listAccounts, listInstallations, listUserRepos, markSetupPending,
  setDefaultToken, SIGNED_OUT_STORE, takeLoginNotice, type Installation, type SavedAccount, type TokenReport, type UserRepo,
} from "../../lib/auth";
import { listMyInvitations, SIGNUP_URL } from "../../lib/team";
import { isMobile, THIS_DEVICE } from "../../lib/platform";
import { LocalSetup } from "../common/LocalSetup";
import type { Project } from "../../lib/types";
import { tr, trx } from "../../lib/i18n";
import { LanguageSelect } from "../common/LanguageSelect";
import { copyText } from "../../lib/clipboard";

interface SetupViewProps {
  /** 使うリポジトリが決まった（トークンはもうアプリの中にしまってある）。inviteNext なら、はじめたあと 設定 → 接続 を開く。
   * folder は、新しく作ってこの PC にクローンしたときの作業フォルダ */
  onDone: (owner: string, repo: string, inviteNext?: boolean, folder?: string) => Promise<void>;
  /** セットアップの途中で閉じて、開き直した。ログインが生きていれば 2.（使い方を選ぶ）から */
  resume?: boolean;
  /** 別のアカウントを足しているところ（足す前のアカウントの名前）。上に「やめる（…に戻る）」を出す */
  adding?: string | null;
  /** アカウントがないままローカルのプロジェクトを開いていて、ログインの画面を出した（そのプロジェクトの名前）。上に「…に戻る」を出す */
  fromLocal?: string | null;
  onBackToLocal?: () => void;
  /** この PC にしまってあるアカウントに戻る（足すのをやめた・ほかのアカウントで続ける） */
  onRestoreAccount?: (login: string) => Promise<void>;
  /** ログインできた。前にこの PC で使っていたアカウントで、そのまま続けられるなら true（セットアップはここで終わる） */
  onLoggedIn?: (report: TokenReport) => Promise<boolean>;
  /** はじめに見た目を選んだ（手順の 1. に「見た目」を出し、押すと選び直せる） */
  onLook?: () => void;
  /** GitHub なしで使う（ローカルのプロジェクトを作った・開いた。PC だけ。1.1） */
  onLocalDone?: (project: Project) => Promise<void>;
}

/** ログインのあとに選ぶ使い方: チームを作る（リーダー）／招待を受ける（メンバー）／個人で使う */
type Path = "team" | "join" | "solo";

const PATHS: { id: Path; icon: string; label: string; desc: string }[] = [
  { id: "team", icon: "👥", label: tr("チームを作る"), desc: tr("リーダー向け。リポジトリを用意してメンバーを招待します") },
  { id: "join", icon: "📨", label: tr("招待を受ける"), desc: tr("メンバー向け。名前をリーダーに伝えて、届いた招待で参加します") },
  { id: "solo", icon: "👤", label: tr("個人で使う"), desc: tr("自分だけのリポジトリで使います（あとからチームにもできます）") },
];

/** 新しく作るリポジトリの名前（手順 1 の欄に、はじめに入れておくもの） */
const NEW_NAMES: Record<Path, string> = { team: "team-project", join: "", solo: "my-tasks" };

/** 使い方を選ぶ画面で、届いている招待を確かめに行く間隔 */
const INVITE_POLL_MS = 30000;

/**
 * 招待を受ける画面で、参加したか（使えるリポジトリが増えたか）を確かめる間隔。はじめの 5 分は 5 秒ごと、そのあとは 30 秒ごと。
 * 「GitHub でログイン」の鍵では、参加する前のリポジトリの招待がアプリから見えない（GitHub の決まり）ので、
 * 招待はメールか招待のページで受けてもらい、使えるようになったことにアプリが気づく
 */
const JOIN_POLL_MS = 5000;
const JOIN_SLOW_POLL_MS = 30000;
const JOIN_FAST_MS = 5 * 60 * 1000;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** アカウントを作る流れ: 作っていない → 登録のページを開いた → 作れたのでログインする */
type Signup = "none" | "opened" | "login";

/**
 * 最初のセットアップ。① GitHub にログイン（アカウントがなければ、ここで作ってからログイン。「トークンで入る」もできる）
 * → ② 使い方を選ぶ（チームを作る／招待を受ける／個人で使う。招待が届いていれば「招待を受ける」に印）
 * → ③ 選んだ道だけを出す。チームを作る・個人で使う:「使用するリポジトリを選ぶ」→ もうあるものか新しく作るかを決めて、はじめる。
 * 招待を受ける: 自分の GitHub の名前を大きく出す。招待はメール（か招待のページ）で受け、使えるようになったらアプリが気づいて
 * 「このリポジトリではじめる」を出す。どの道も、最後のボタンでそのままはじめる
 */
export function SetupView({ onDone, resume = false, adding = null, fromLocal = null, onBackToLocal, onRestoreAccount, onLoggedIn, onLook, onLocalDone }: SetupViewProps) {
  const [step, setStep] = useState(0);
  const [path, setPath] = useState<Path | null>(null);
  const [clientId, setClientId] = useState<string | null>(null);
  const [useToken, setUseToken] = useState(false);
  const [signup, setSignup] = useState<Signup>("none");
  const [me, setMe] = useState<TokenReport | null>(null);
  const [repos, setRepos] = useState<UserRepo[] | null>(null);
  const [reposError, setReposError] = useState<string | null>(null);
  // チームを作る・個人で使う: もうあるリポジトリを使う／新しく作る（null は、まだ選んでいない）
  const [mode, setMode] = useState<"existing" | "new" | null>(null);
  const [picked, setPicked] = useState<{ owner: string; repo: string } | null>(null);
  const [check, setCheck] = useState<TokenReport | null>(null);
  const [checking, setChecking] = useState(false);
  const [finishing, setFinishing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [nameCopied, setNameCopied] = useState(false);
  // 新しく作っているところ（作る → Life Manager に許可 → この PC に。CreateRepoFlow）
  const [createBusy, setCreateBusy] = useState(false);
  // Life Manager App を入れる画面（使用するリポジトリを選ぶ・リポジトリを追加する）と、入れてある先
  const [installUrl, setInstallUrl] = useState("");
  const [installations, setInstallations] = useState<Installation[] | null>(null);
  // 届いている招待の数（使い方を選ぶ画面で、「招待を受ける」に印をつける）
  const [inviteCount, setInviteCount] = useState(0);
  // 参加したリポジトリを使えるか確かめているところ
  const [joining, setJoining] = useState<string | null>(null);
  // 招待を受ける画面を開いたとき、もう参加していたリポジトリ（あとから増えたものを「参加しました」と出す）
  const [joinBaseline, setJoinBaseline] = useState<Set<string> | null>(null);
  // 招待に参加したが、まだ使えない（リーダーが Life Manager を入れていない）
  const [joinProblem, setJoinProblem] = useState<{ fullName: string; message: string } | null>(null);
  const [joinTextCopied, setJoinTextCopied] = useState(false);
  // 最初に出す知らせ（この PC の期限が来た・ログアウトした）
  const [notice, setNotice] = useState<{ kind: "expired" } | { kind: "signed-out"; login: boolean } | null>(null);
  // この PC にしまってあるアカウント（ログインの画面から、そのアカウントに戻れる）
  const [savedAccounts, setSavedAccounts] = useState<SavedAccount[]>([]);
  const [restoring, setRestoring] = useState<string | null>(null);
  // GitHub なしで使う（ローカルのプロジェクトを始める）の画面を出している
  const [local, setLocal] = useState(false);

  useEffect(() => {
    // セットアップの途中という印（使うリポジトリを選ぶ前に閉じても、次は続きから）。
    // ローカルのプロジェクトから来たときは付けない（閉じたら、次もそのプロジェクトを開く）
    if (!fromLocal) markSetupPending(true);
    authClientId()
      .then(setClientId)
      .catch(() => setClientId(""));
    authInstallUrl().then(setInstallUrl).catch(() => {});
    listAccounts().then(setSavedAccounts).catch(() => {});
    takeLoginNotice()
      .then((expired) => {
        if (expired) setNotice({ kind: "expired" });
      })
      .catch(() => {});
    try {
      const out = sessionStorage.getItem(SIGNED_OUT_STORE);
      if (out) {
        sessionStorage.removeItem(SIGNED_OUT_STORE);
        setNotice({ kind: "signed-out", login: out === "app" || out === "oauth" });
      }
    } catch {
      // 知らせを出せなくても、ログインはできる
    }
  }, []);
  const canLogin = !!clientId;
  const byLogin = me?.kind === "app";
  const meExpiry = me && byLogin ? expiryOf(me) : null;

  // ログインした人が変わったら、前の人の一覧は使わない
  function signedIn(report: TokenReport) {
    setMe(report);
    setRepos(null);
    setInstallations(null);
    setPath(null);
    setPicked(null);
    setStep(1);
  }

  // 続きから: ログインが生きていれば、だれかを出して 2. へ（切れていれば 1. のまま。知らせは出さない）。
  // 前にこの PC で使っていたアカウントなら、ログインし直したときと同じく、そのまま続きから（7-20）
  useEffect(() => {
    if (!resume) return;
    let alive = true;
    checkToken({ repos: [] })
      .then(async (r) => {
        if (!alive) return;
        if (onLoggedIn && (await onLoggedIn(r))) return;
        if (alive) signedIn(r);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [resume]);

  // ログインできた・トークンを入れた → だれのトークンかを出す（前にこの PC で使っていたアカウントなら、そのまま続きから）
  async function loggedIn() {
    setError(null);
    try {
      const report = await checkToken({ repos: [] });
      if (onLoggedIn && (await onLoggedIn(report))) return;
      signedIn(report);
    } catch (e) {
      setError(String(e));
    }
  }

  // しまってあるアカウントに戻る
  async function restore(login: string) {
    if (!onRestoreAccount) return;
    setRestoring(login);
    setError(null);
    try {
      await onRestoreAccount(login);
    } catch (e) {
      setError(String(e));
      setRestoring(null);
    }
  }

  // 使えるリポジトリを読む（2. に来たとき・招待に参加したとき・「読み直す」）。pick があれば、読んだあとそれを選ぶ
  const loadRepos = useCallback(async (pick?: string) => {
    try {
      const list = await listUserRepos();
      setRepos(list);
      setReposError(null);
      const found = pick ? list.find((r) => r.full_name.toLowerCase() === pick.toLowerCase()) : undefined;
      if (found) setPicked({ owner: found.owner.login, repo: found.name });
    } catch (e) {
      setRepos((prev) => prev ?? []);
      setReposError(String(e));
    }
  }, []);

  // Life Manager App を入れてある先（ログインのときだけ。初回は「使用するリポジトリを選ぶ」、あれば「リポジトリを追加する」）
  const loadInstallations = useCallback(async () => {
    try {
      setInstallations(await listInstallations());
    } catch {
      setInstallations([]);
    }
  }, []);

  useEffect(() => {
    if (step < 1 || repos !== null) return;
    loadRepos();
    if (byLogin) loadInstallations();
  }, [step, repos, loadRepos, byLogin, loadInstallations]);

  // 使い方を選ぶ画面: 届いている招待を数える（あいだに届いたときも気づけるよう、30 秒ごとに）
  useEffect(() => {
    if (step !== 1) return;
    let alive = true;
    const load = () =>
      listMyInvitations()
        .then((d) => {
          if (alive) setInviteCount(d.repos.filter((r) => !r.expired).length + d.orgs.length);
        })
        .catch(() => {});
    load();
    const timer = window.setInterval(load, INVITE_POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [step]);

  // 自分のリポジトリ（管理者のもの。チームを作る・個人で使う）と、参加したリポジトリ（招待を受ける）
  const ownRepos = useMemo(
    () => (repos ?? []).filter((r) => r.owner.login.toLowerCase() === me?.login.toLowerCase() || r.permissions?.admin),
    [repos, me],
  );
  const joinedRepos = useMemo(() => (repos ?? []).filter((r) => r.owner.login.toLowerCase() !== me?.login.toLowerCase()), [repos, me]);
  // 招待を受ける画面を開いてから参加したもの（GitHub の画面で受けた）と、前から参加しているもの
  const newlyJoined = useMemo(
    () => (joinBaseline ? joinedRepos.filter((r) => !joinBaseline.has(r.full_name.toLowerCase())) : []),
    [joinedRepos, joinBaseline],
  );
  const otherJoined = useMemo(() => joinedRepos.filter((r) => !newlyJoined.includes(r)), [joinedRepos, newlyJoined]);

  // 招待を受ける: 開いたときに使えたリポジトリを覚えておく
  useEffect(() => {
    if (step !== 2 || path !== "join" || joinBaseline !== null || repos === null) return;
    setJoinBaseline(new Set(repos.map((r) => r.full_name.toLowerCase())));
  }, [step, path, joinBaseline, repos]);

  // 招待を受ける: GitHub の画面で参加すると使えるリポジトリが増えるので、確かめ続ける
  useEffect(() => {
    if (step !== 2 || path !== "join") return;
    const started = Date.now();
    let alive = true;
    let timer = 0;
    const tick = async () => {
      await loadRepos();
      if (alive) timer = window.setTimeout(tick, Date.now() - started < JOIN_FAST_MS ? JOIN_POLL_MS : JOIN_SLOW_POLL_MS);
    };
    timer = window.setTimeout(tick, JOIN_POLL_MS);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [step, path, loadRepos]);

  // もうあるリポジトリを使う: まだ選んでいなければ、いちばん最近のものを選んでおく
  useEffect(() => {
    if (step !== 2 || !path || path === "join" || mode !== "existing" || picked || repos === null) return;
    const first = ownRepos[0];
    if (first) setPicked({ owner: first.owner.login, repo: first.name });
  }, [step, path, mode, picked, repos, ownRepos]);

  // 選んだリポジトリを使えるか確かめる
  useEffect(() => {
    setCheck(null);
    if (!picked) return;
    let alive = true;
    setChecking(true);
    checkToken({ repos: [picked] })
      .then((r) => alive && setCheck(r))
      .catch((e) => alive && setError(String(e)))
      .finally(() => alive && setChecking(false));
    return () => {
      alive = false;
    };
  }, [picked]);

  const pickedOk = !!check && check.repos[0]?.ok;
  // 自分のアカウントに Life Manager App が入っているか（参加しているリポジトリの持ち主の分は数えない）
  const ownInstall = !!me && !!installations?.some((i) => i.account.login.toLowerCase() === me.login.toLowerCase());
  const startReady = mode === "existing" && !!picked && pickedOk;
  const team = path === "team";
  const startLabel = team ? tr("はじめて、メンバーを招待する") : tr("はじめる");

  function choose(p: Path) {
    setPath(p);
    setMode(null);
    setPicked(null);
    setError(null);
    setJoinProblem(null);
    setJoinBaseline(null);
    setStep(2);
  }

  function back() {
    setError(null);
    setJoinProblem(null);
    // チームを作る・個人で使う: もうある／新しく作る を選び直す
    if (step === 2 && mode !== null) {
      setMode(null);
      setPicked(null);
      return;
    }
    if (step === 2) setPath(null);
    setStep((s) => Math.max(0, s - 1));
  }

  async function copyName() {
    if (!me) return;
    try {
      await copyText(me.login);
      setNameCopied(true);
    } catch {
      // コピーできなくても、名前は画面に出ている
    }
  }

  // もうあるリポジトリを使う: 選んだもので、はじめる（チームなら、はじめたあと 設定 → 接続 を開く）
  async function start() {
    if (!startReady || finishing || !picked) return;
    await startWith(picked.owner, picked.repo, team);
  }

  async function startWith(owner: string, repo: string, inviteNext = false, folder?: string) {
    setFinishing(true);
    setError(null);
    try {
      await onDone(owner, repo, inviteNext, folder);
    } catch (e) {
      setError(String(e));
      setFinishing(false);
    }
  }

  // このリポジトリではじめる: 参加したリポジトリを使えるのを確かめて、そのままはじめる。
  // 参加したばかりは使えるようになるまで少しかかることがあるので、何度か確かめる
  async function joinAndStart(fullName: string) {
    setJoinProblem(null);
    setJoining(fullName);
    const [owner, repo] = fullName.split("/");
    let message = "";
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        const r = await checkToken({ repos: [{ owner, repo }] });
        if (r.repos[0]?.ok) {
          setJoining(null);
          await startWith(owner, repo);
          return;
        }
        message = r.repos[0]?.message ?? "";
      } catch (e) {
        message = String(e);
      }
      await sleep(2000);
    }
    setJoining(null);
    setJoinProblem({ fullName, message });
    await loadRepos();
  }

  async function copyJoinText() {
    if (!joinProblem) return;
    const [, repo] = joinProblem.fullName.split("/");
    const text = tr("{fullName} に参加しました。Life Manager で使えるように、このリポジトリに Life Manager App を入れてください。Life Manager の「使用するリポジトリを選ぶ」か「リポジトリを追加する」で {repo} を選びます。", { fullName: joinProblem.fullName, repo });
    try {
      await copyText(text);
      setJoinTextCopied(true);
    } catch {
      // コピーできなくても、文は画面に出ている
    }
  }

  const steps = [tr("GitHub にログイン"), tr("使い方を選ぶ"), PATHS.find((p) => p.id === path)?.label ?? tr("準備する")];

  const signupTips = (
    <ul className="setup-tips">
      <li>{tr("メールに届く数字のコードを入れると、登録が終わります。届かないときは迷惑メールのフォルダも見てください。")}</li>
      <li>{tr("使い方などの質問が出たら、飛ばして（Skip）かまいません。")}</li>
      <li>
        {tr("ブラウザが開かないとき:")}{" "}
        <button type="button" className="link-button" onClick={() => openUrl(SIGNUP_URL).catch(() => {})}>
          github.com/signup
        </button>
      </li>
    </ul>
  );

  return (
    <div className="setup-view">
      <div className="setup-card">
        <LanguageSelect className="lang-select--setup" />
        <h1 className="setup-title">{tr("Life Manager へようこそ")}</h1>
        <p className="setup-sub">{tr("タスク（GitHub の Issue）と git の作業をひとつの画面で。")}</p>
        {local && onLocalDone && <LocalSetup onDone={onLocalDone} onCancel={() => setLocal(false)} />}
        {!local && <ol className="setup-steps">
          {onLook && (
            <li className="done">
              <button type="button" className="link-button setup-look" onClick={onLook} title={tr("見た目を選び直す")}>
                {tr("1. 見た目")}
              </button>
            </li>
          )}
          {steps.map((s, i) => (
            <li key={s} className={i < step ? "done" : i === step ? "on" : ""}>
              {i + (onLook ? 2 : 1)}. {s}
            </li>
          ))}
        </ol>}

        {/* 別のアカウントを足しているところ: ブラウザの GitHub を切り替えてからログインする。やめると前のアカウントに戻る */}
        {adding && (
          <div className="setup-adding">
            <div>
              {trx("<0>別のアカウントを追加しています</0>（{adding} はしまってあります）。", { adding }, [<b />])}
              {step === 0 && !local && (
                <>
                  {trx("先に、<0>ブラウザの GitHub を、追加したいアカウントに切り替えて</0>ください（GitHub の右上のアイコン →「Switch account」か「Add account」）。 今のアカウントのままだと、同じアカウントが入ります。", undefined, [<b />])}
                </>
              )}
            </div>
            <button type="button" className="btn-sm" disabled={restoring !== null} onClick={() => restore(adding)}>
              {restoring === adding ? tr("戻っています…") : tr("やめる（{adding} に戻る）", { adding })}
            </button>
          </div>
        )}

        {/* ローカルのプロジェクトからログインの画面を出したとき: やめて、そのプロジェクトに戻る */}
        {fromLocal && onBackToLocal && (
          <button type="button" className="btn-sm" onClick={onBackToLocal}>
            {tr("← 「{name}」に戻る", { name: fromLocal })}
          </button>
        )}

        {/* この PC にしまってあるアカウント（足している途中で閉じた・ログアウトしたあとなど）に戻れる */}
        {step === 0 && !local && !adding && onRestoreAccount && savedAccounts.length > 0 && (
          <div className="setup-saved">
            <span>{trx("{THIS_DEVICE}でログインしたアカウントで続ける:", { THIS_DEVICE })}</span>
            {savedAccounts.map((a) => (
              <button key={a.login} type="button" className="btn-sm setup-saved-account" disabled={restoring !== null} onClick={() => restore(a.login)}>
                {a.avatar_url ? <img src={a.avatar_url} alt="" /> : <span aria-hidden="true">👤</span>}
                {restoring === a.login ? tr("戻っています…") : a.login}
              </button>
            ))}
          </div>
        )}

        {step === 0 && !local && notice && (
          <div className="setup-notice">
            {notice.kind === "expired" ? (
              <>{trx("{THIS_DEVICE}で使う期限が来たので、ログインの鍵を消しました。もう一度ログインしてください。", { THIS_DEVICE })}</>
            ) : (
              <>
                {trx("ログアウトしました（{THIS_DEVICE}から鍵を消しました）。", { THIS_DEVICE })}
                {notice.login && (
                  <>
                    {trx("GitHub での Life Manager の許可も取り消すときは <0>GitHub の画面を開く</0>（Life Manager App の Revoke を押します）。", undefined, [
                      <button type="button" className="link-button" onClick={() => openUrl(APP_AUTHORIZATIONS_PAGE).catch(() => {})} />,
                    ])}
                  </>
                )}
              </>
            )}
          </div>
        )}

        {step === 0 && !local && (
          <>
            {(useToken || clientId === "") && (
              <>
                <TokenEntry repos={[]} saveLabel={tr("このトークンで入る")} onSave={async (t) => { await setDefaultToken(t); await loggedIn(); }}
                  onCancel={canLogin ? () => setUseToken(false) : undefined} />
                {clientId === "" && (
                  <p className="setup-alt">
                    {tr("GitHub のアカウントがないとき:")}
                    <button type="button" className="link-button" onClick={() => openUrl(SIGNUP_URL).catch(() => {})}>
                      {tr("GitHub で作る ↗")}
                    </button>
                    {tr("（作ったら、上のボタンからトークンを作ります）")}
                  </p>
                )}
              </>
            )}

            {canLogin && !useToken && signup === "none" && (
              <>
                <div className="setup-choices">
                  <div
                    className="setup-choice"
                    title={tr("ログインすると、このアプリがあなたの代わりに読み書きできるようになります。読み書きできるのは、あなたが選んだリポジトリ（Life Manager を入れたリポジトリ）の Issue やファイルです。GitHub の設定（Applications）から、いつでも取り消せます。チームでは、リーダーがリポジトリに Life Manager を入れてメンバーを招待し、メンバーはそれぞれ自分のアカウントでログインします。")}
                  >
                    <h3>{tr("アカウントを持っている")}</h3>
                    <ul>
                      <li>{tr("自分の GitHub のアカウントで入ります")}</li>
                      <li>{tr("パスワードはアプリに渡りません")}</li>
                    </ul>
                    <GitHubLogin onDone={loggedIn} />
                  </div>
                  <div className="setup-choice setup-choice--new">
                    <h3>{tr("持っていない（5 分ほど）")}</h3>
                    <ul>
                      <li>{trx("<0>メールアドレス</0>: 今すぐ受け取れるもの（途中で数字のコードが届きます）", undefined, [<b />])}</li>
                      <li>{trx("<0>パスワード</0>: 15 文字以上か、8 文字以上で数字と英小文字を入れる", undefined, [<b />])}</li>
                      <li>{trx("<0>ユーザー名</0>: 英数字とハイフン。チームに伝える名前で、公開されます", undefined, [<b />])}</li>
                    </ul>
                    <button type="button" className="btn-sm setup-signup" onClick={() => { openUrl(SIGNUP_URL).catch(() => {}); setSignup("opened"); }}>
                      {tr("GitHub で作る ↗")}
                    </button>
                  </div>
                </div>
                {onLocalDone && !adding && !fromLocal && !isMobile && (
                  <button type="button" className="btn-sm setup-local" onClick={() => setLocal(true)}
                    title={tr("GitHub のアカウントがなくても、タスク・ボード・ガント・日誌と、この PC の git を使えます。あとから GitHub へ移せます")}>
                    {tr("📁 GitHub なしで使う（この PC だけ）")}
                  </button>
                )}
                <p className="setup-alt">
                  {tr("学校から「トークンを使って」と言われたとき：")}
                  <button type="button" className="link-button" onClick={() => setUseToken(true)}>
                    {tr("トークンで入る")}
                  </button>
                </p>
              </>
            )}

            {canLogin && !useToken && signup === "opened" && (
              <div className="setup-signup-wait">
                <p className="setup-lead">{tr("ブラウザで GitHub の登録のページを開きました。登録を終えたら、ここに戻って押してください。")}</p>
                <button type="button" className="gh-login-button" onClick={() => setSignup("login")}>
                  {tr("作れた・ログインへ")}
                </button>
                {signupTips}
                <button type="button" className="link-button" onClick={() => setSignup("none")}>
                  {tr("← 最初の画面に戻る")}
                </button>
              </div>
            )}

            {canLogin && !useToken && signup === "login" && (
              <div className="setup-signup-wait">
                <GitHubLogin onDone={loggedIn} autoStart label={tr("作れた・ログインへ")} />
                <button type="button" className="link-button" onClick={() => setSignup("opened")}>
                  {tr("← 登録がまだ終わっていない")}
                </button>
              </div>
            )}
          </>
        )}

        {step === 1 && (
          <>
            {me && (
              <div className="setup-me">
                {me.avatar_url && <img src={me.avatar_url} alt="" />}
                <span>
                  {trx("ログイン中：<0>{login}</0>", { login: me.login }, [<b />])}
                </span>
                {meExpiry && <span className="setup-me-expiry">{trx("（期限 {date}）", { date: meExpiry.date })}</span>}
              </div>
            )}
            <h2 className="setup-ask">{tr("どのように使いますか？")}</h2>
            <div className="setup-picks">
              {PATHS.map((p) => {
                const hot = p.id === "join" && inviteCount > 0;
                return (
                  <button key={p.id} type="button" className={`setup-pick${hot ? " setup-pick--hot" : ""}`} onClick={() => choose(p.id)}>
                    <span className="setup-pick-icon" aria-hidden="true">{p.icon}</span>
                    <span className="setup-pick-body">
                      <span className="setup-pick-title">
                        {p.label}
                        {hot && <span className="setup-pick-badge">{trx("{inviteCount} 件届いています", { inviteCount })}</span>}
                      </span>
                      <span className="setup-pick-desc">{p.desc}</span>
                    </span>
                    <span className="setup-pick-go" aria-hidden="true">›</span>
                  </button>
                );
              })}
            </div>
          </>
        )}

        {step === 2 && path === "join" && (
          <>
            {me && (
              <>
                <div className="setup-name">
                  {me.avatar_url && <img src={me.avatar_url} alt="" />}
                  <div className="setup-name-body">
                    <div className="setup-name-k">{tr("あなたの GitHub の名前")}</div>
                    <div className="setup-name-v">{me.login}</div>
                  </div>
                  <button type="button" className="btn-sm" onClick={copyName} title={tr("チームのリーダーに伝えて、リポジトリに招待してもらいます")}>
                    {nameCopied ? tr("✔ コピーしました") : tr("コピー")}
                  </button>
                </div>
              </>
            )}
            <ol className="setup-join-steps">
              <li>{tr("この名前をリーダーに伝える")}</li>
              <li>
                {trx("招待のメールが届いたら「<0>View invitation</0>」→「<1>Accept invitation</1>」（リーダーから届いたリンクを開いても同じ）", undefined, [<b />, <b />])}
              </li>
              <li>{tr("参加するとアプリが自動で見つけます")}</li>
            </ol>
            {newlyJoined.length === 0 ? (
              <p className="setup-wait">
                <i className="spinner" aria-hidden="true" /> {" "}{tr("参加を待っています…")}
              </p>
            ) : (
              newlyJoined.map((r) => (
                <div key={r.full_name} className="setup-joined-new">
                  <b>{trx("✔ {full_name} に参加しました", { full_name: r.full_name })}</b>
                  <span className="setup-note">
                    {r.owner.type === "Organization" ? tr("組織 {login} のリポジトリ", { login: r.owner.login }) : tr("{login} さんのリポジトリ", { login: r.owner.login })}
                    {r.private ? tr("・非公開") : ""}
                  </span>
                  <button type="button" className="btn-primary" disabled={!!joining || finishing} onClick={() => joinAndStart(r.full_name)}>
                    {tr("このリポジトリではじめる")}
                  </button>
                </div>
              ))
            )}
            {joining && (
              <p className="setup-note">
                <i className="spinner" aria-hidden="true" /> {" "}{trx("{joining} を使えるか確かめています…", { joining })}
              </p>
            )}
            {joinProblem && (
              <div className="setup-note setup-note--warn">
                <b>{trx("{fullName} に参加しましたが、まだ使えません。", { fullName: joinProblem.fullName })}</b>
                {joinProblem.message && <div>{joinProblem.message}</div>}
                <div className="setup-install">
                  <button type="button" className="btn-sm" onClick={copyJoinText}>{joinTextCopied ? tr("✔ コピーしました") : tr("リーダーに送る文をコピー")}</button>
                  <button type="button" className="link-button" onClick={() => joinAndStart(joinProblem.fullName)}>{tr("もう一度確かめる")}</button>
                </div>
              </div>
            )}
            {otherJoined.length > 0 && (
              <div className="setup-joined">
                <p className="setup-note">{tr("ほかに参加しているリポジトリ")}</p>
                {otherJoined.map((r) => (
                  <div key={r.full_name} className="setup-joined-row">
                    {r.owner.avatar_url && <img src={r.owner.avatar_url} alt="" />}
                    <span className="setup-joined-name">{r.full_name}</span>
                    {r.private && <span className="setup-repo-badge">{tr("非公開")}</span>}
                    <button type="button" className="btn-sm" disabled={!!joining || finishing} onClick={() => joinAndStart(r.full_name)}>
                      {tr("はじめる")}
                    </button>
                  </div>
                ))}
              </div>
            )}
            <p className="setup-note">
              {tr("招待はアプリの中には出ません。参加する前のリポジトリは、GitHub の決まりでアプリから見えないためです。参加したのに、しばらくしても出てこないときは、リーダーに「そのリポジトリに Life Manager を入れて」と伝えてください。")}
            </p>
          </>
        )}

        {step === 2 && (path === "team" || path === "solo") && (
          <>
            <p className="setup-lead">{team ? tr("チームで使うリポジトリを用意して、メンバーを招待します。") : tr("自分だけのリポジトリでタスクを管理します。")}</p>
            {mode === null && (
              <div className="wizard-choices">
                <button type="button" className="wizard-choice" onClick={() => { setMode("existing"); setError(null); }}>
                  <span className="wizard-choice-icon" aria-hidden="true">📂</span>
                  <span className="wizard-choice-body">
                    {trx("<0>もうあるリポジトリを使う</0><1>GitHub にあるリポジトリを Life Manager に許可して使います</1>", undefined, [<b />, <span />])}
                  </span>
                </button>
                <button type="button" className="wizard-choice" onClick={() => { setMode("new"); setError(null); }}>
                  <span className="wizard-choice-icon" aria-hidden="true">✨</span>
                  <span className="wizard-choice-body">
                    {isMobile
                      ? trx("<0>新しく作る</0><1>作る → Life Manager に許可、の順に進めます</1>", undefined, [<b />, <span />])
                      : trx("<0>新しく作る</0><1>作る → Life Manager に許可 → この PC に持ってくる、の順に進めます</1>", undefined, [<b />, <span />])}
                  </span>
                </button>
              </div>
            )}

            {mode === "existing" && (
              <>
                <ol className="setup-path-steps">
                  {byLogin && me && installUrl && (
                    <li>
                      {trx("<0>Life Manager に許可する</0>（使うリポジトリだけを選びます）", undefined, [<b />])}
                      <RepoAccess me={me} installUrl={installUrl} installations={installations} primary={!ownInstall}
                        onChanged={async (added) => {
                          await loadInstallations();
                          await loadRepos(added.length === 1 ? added[0] : undefined);
                        }} />
                    </li>
                  )}
                  <li>
                    <b>{tr("使うリポジトリを選ぶ")}</b>
                    <div className="setup-radio">
                      {ownRepos.length > 0 ? (
                        <select className="select-sm" value={picked ? `${picked.owner}/${picked.repo}` : ""}
                          onChange={(e) => {
                            const [owner, repo] = e.target.value.split("/");
                            if (owner && repo) setPicked({ owner, repo });
                          }}>
                          {!picked && <option value="">{tr("選ぶ")}</option>}
                          {ownRepos.map((r) => (
                            <option key={r.full_name} value={r.full_name}>
                              {r.full_name}{r.private ? tr("（非公開）") : ""}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <span className="setup-note">{repos === null ? tr("読んでいます…") : byLogin ? tr("まだありません（上で許可するとここに出ます）") : tr("まだありません")}</span>
                      )}
                      <button type="button" className="link-button" onClick={() => { loadRepos(); if (byLogin) loadInstallations(); }}
                        title={tr("GitHub で許可したあとなど、使えるリポジトリをもう一度読みます")}>
                        {tr("読み直す")}
                      </button>
                    </div>
                  </li>
                </ol>
                {checking && (
                  <p className="setup-note">
                    <i className="spinner" aria-hidden="true" /> {" "}{tr("使えるか確かめています…")}
                  </p>
                )}
                {check && check.repos[0] && !check.repos[0].ok && <TokenReportView report={check} installUrl={installUrl} />}
                {check && check.repos[0]?.ok && check.repos[0].message && <p className="setup-note">⚠ {check.repos[0].message}</p>}
                {reposError && <p className="token-error">{trx("リポジトリの一覧を読めませんでした（{reposError}）", { reposError })}</p>}
              </>
            )}

            {mode === "new" && (
              <CreateRepoFlow
                defaultName={NEW_NAMES[path]}
                finishLabel={() => startLabel}
                onFinish={(o, r, folder) => startWith(o, r, team, folder)}
                onBack={() => setMode(null)}
                onBusyChange={setCreateBusy}
              />
            )}

            {mode !== "new" && (
              <p className="setup-note">
                {team
                  ? tr("はじめると 設定 → 接続 が開きます。「参加の案内をコピー」してチャットなどに貼り、届いた名前を貼って招待します。")
                  : tr("あとから 設定 → 接続 でメンバーを招待すれば、チームで使えます。")}
              </p>
            )}
          </>
        )}

        {!local && error && <p className="token-error">{error}</p>}

        {!local && !(step === 2 && mode === "new") && (
          <div className="setup-actions">
            <button type="button" className="btn-sm" style={{ visibility: step > 0 ? "visible" : "hidden" }} disabled={finishing || createBusy}
              onClick={back}>
              {tr("← 戻る")}
            </button>
            {step === 2 && mode === "existing" && (path === "team" || path === "solo") && (
              <button type="button" className="btn-primary" disabled={!startReady || finishing} onClick={start}>
                {finishing ? tr("準備しています…") : startLabel}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
