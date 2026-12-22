import { useEffect, useRef, useState, type ReactNode } from "react";
import { drawBurst, drawRise, drawSmoke, makeShell, seatsOf, STILL_AT } from "../../lib/hanabi";
import { SummerHills, SummerStars } from "../common/SummerSky";

/** 花火が開くまでの秒（ここで音も鳴らす） */
export const OPEN_AT = 2.4;
/** 字が出始める秒・ボタンが出る秒・動きが終わる秒（煙が消える） */
const TITLE_AT = 5.6;
const BUTTONS_AT = 7.4;
const END_AT = OPEN_AT + 11;

/** 座っている後ろ姿の、頭の形（髪） */
const HEADS = [
  "M0 -44 C15 -44 21 -33 20 -21 C19 -7 11 2 0 2 C-11 2 -19 -7 -20 -21 C-21 -33 -15 -44 0 -44Z",
  "M0 -42 C-9 -42 -10 -56 0 -57 C10 -56 9 -42 0 -42 C15 -42 21 -32 20 -20 C19 -6 11 2 0 2 C-11 2 -19 -6 -20 -20 C-21 -32 -15 -42 0 -42Z",
  "M0 -44 C17 -44 24 -32 23 -16 L24 4 C12 9 -12 9 -24 4 L-23 -16 C-24 -32 -17 -44 0 -44Z",
];
const BODY =
  "M-34 66 C-44 48 -45 24 -34 15 C-27 9 -14 8 -8 2 L-7 -6 H7 L8 2 C14 8 27 9 34 15 C45 24 44 48 34 66 C42 74 50 82 50 91 C50 99 32 101 0 101 C-32 101 -50 99 -50 91 C-50 82 -42 74 -34 66 Z";
/** 1 人ずつの、髪と大きさ */
const PEOPLE = [
  { head: 0, s: 1 },
  { head: 1, s: 0.94 },
  { head: 0, s: 1.05 },
  { head: 2, s: 0.9 },
  { head: 1, s: 1 },
  { head: 0, s: 0.95 },
  { head: 2, s: 1 },
  { head: 0, s: 0.92 },
];

interface HanabiNightProps {
  title: string;
  /** 題の下の一行（終えた数・見積もり・期限・人数） */
  note: string;
  team: number;
  still: boolean;
  buttons: ReactNode;
}

/**
 * サマーのテーマでマイルストーンを達成したとき: 大きな花火を一発、チームの人数の後ろ姿が縁側に並んで見上げる。
 * 光が落ちるあいだに題が出て、暗くなっても題は残る。くり返さない。still では、開いた花火と字を、はじめから出す
 */
export function HanabiNight({ title, note, team, still, buttons }: HanabiNightProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const floor = useRef<HTMLSpanElement>(null);
  const rims = useRef<SVGGElement>(null);
  // 見えないボタンを押せないように、出るまでは置かない
  const [ready, setReady] = useState(still);
  const seats = seatsOf(team);

  useEffect(() => {
    if (still) return;
    const id = window.setTimeout(() => setReady(true), BUTTONS_AT * 1000);
    return () => window.clearTimeout(id);
  }, [still]);

  useEffect(() => {
    const el = canvas.current;
    const c = el?.getContext("2d");
    if (!el || !c) return;
    const shell = makeShell(42);
    const dpr = Math.min(1.5, window.devicePixelRatio || 1);
    let w = 0;
    let h = 0;
    const draw = (q: number) => {
      c.setTransform(dpr, 0, 0, dpr, 0, 0);
      c.clearRect(0, 0, w, h);
      const r = Math.max(120, Math.min(w * 0.4, h * 0.46));
      const y = h * 0.35;
      drawRise(c, w / 2, h * 0.76, y, (q + 2.1) / 2.1);
      drawSmoke(c, w / 2, y, r * 0.9, q);
      const level = drawBurst(c, w / 2, y, r, "big", shell, q);
      if (floor.current) floor.current.style.opacity = (level * 0.8).toFixed(3);
      if (rims.current) rims.current.style.opacity = level.toFixed(3);
    };
    const fit = () => {
      w = el.clientWidth;
      h = el.clientHeight;
      el.width = Math.round(w * dpr);
      el.height = Math.round(h * dpr);
      if (still) draw(STILL_AT);
    };
    fit();
    window.addEventListener("resize", fit);
    let raf = 0;
    if (!still) {
      const from = performance.now();
      const step = (now: number) => {
        const t = (now - from) / 1000;
        draw(t - OPEN_AT);
        if (t < END_AT) raf = requestAnimationFrame(step);
      };
      raf = requestAnimationFrame(step);
    }
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", fit);
    };
  }, [still]);

  const pitch = 122;
  const width = seats * pitch + 60;
  return (
    <>
      <div className="hn-sky" aria-hidden="true">
        <SummerStars count={110} seed={21} />
        <canvas ref={canvas} />
        <SummerHills />
      </div>
      <div className="hn-floor" aria-hidden="true">
        <span ref={floor} />
      </div>
      <svg className="hn-people" viewBox={`0 0 ${width} 170`} preserveAspectRatio="xMidYMax meet" aria-hidden="true">
        {PEOPLE.slice(0, seats).map((p, i) => (
          <g key={i} transform={`translate(${30 + pitch * (i + 0.5)} 62) scale(${p.s})`}>
            <ellipse className="sit" cx="0" cy="98" rx="66" ry="9" />
            <path d={BODY} />
            <path d={HEADS[p.head]} />
          </g>
        ))}
        {/* 花火が開いたときだけ、ふちが光る */}
        <g ref={rims} className="rim">
          {PEOPLE.slice(0, seats).map((p, i) => (
            <g key={i} transform={`translate(${30 + pitch * (i + 0.5)} 62) scale(${p.s})`}>
              <path d="M-38 58 C-45 42 -44 23 -34 15 C-27 9 -14 8 -8 2" />
              <path d="M38 58 C45 42 44 23 34 15 C27 9 14 8 8 2" />
              <path d={HEADS[p.head]} />
            </g>
          ))}
        </g>
      </svg>
      <div className="hn-eave" aria-hidden="true" />
      <div className="hn-words" style={{ animationDelay: `${TITLE_AT}s` }}>
        <div className="hn-title">{title}</div>
        <div className="hn-note" style={{ animationDelay: `${TITLE_AT + 1.4}s` }}>
          {note}
        </div>
      </div>
      {ready && (
        <div className="ms-cel-btns hn-btns" onClick={(e) => e.stopPropagation()}>
          {buttons}
        </div>
      )}
    </>
  );
}
