import { useEffect, useMemo, useRef } from "react";
import { clamp, drawBurst, drawRise, drawSmoke, HANABI, hanabiAt, makeShell, nextDraw, onHanabiLight, PLAN, RISE, seeded, shine, STILL_AT } from "../../lib/hanabi";
import { isIdle, onIdleChange } from "../../lib/idle";

/** うすい星（場所は、いつも同じ） */
export function SummerStars({ count = 64, seed = 5 }: { count?: number; seed?: number }) {
  const stars = useMemo(() => {
    const r = seeded(seed);
    return Array.from({ length: count }, () => ({ x: r() * 100, y: r() * 62, o: 0.12 + r() * 0.5, s: r() < 0.12 ? 1 : 0.65 }));
  }, [count, seed]);
  return (
    <svg className="sm-stars" aria-hidden="true">
      {stars.map((s, i) => (
        <circle key={i} cx={`${s.x}%`} cy={`${s.y}%`} r={s.s} opacity={s.o} />
      ))}
    </svg>
  );
}

/** 遠くの丘（手前と奥の 2 つ。下は、机や床に続く暗い地面） */
export function SummerHills() {
  return (
    <svg className="sm-hills" viewBox="0 0 1280 176" preserveAspectRatio="none" aria-hidden="true">
      <path className="far" d="M0 62 C120 40 210 30 340 44 S560 66 700 46 900 22 1030 36 1200 58 1280 44 V176 H0Z" />
      <path className="near" d="M0 80 C160 66 300 72 460 76 S800 64 960 72 1180 80 1280 70 V176 H0Z" />
    </svg>
  );
}

/**
 * サマーの背景: 夜空に、花火が 18 秒に一発ずつ上がる。遠くに丘、手前に蛍が 2 匹。
 * 描くのは花火のまわりだけの小さい canvas で、煙まで消えたら次の一発まで何も描かない。窓が前面にないあいだは止める（lib/idle.ts）。
 * still（背景の動きを止めている）では、開いた花火を 1 枚だけ描いておく
 */
export function SummerSky({ still }: { still: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const c = canvas?.getContext("2d");
    if (!canvas || !c) return;
    const dpr = Math.min(1.25, window.devicePixelRatio || 1);
    const shells = PLAN.map((_, i) => makeShell(100 + i * 7));
    let at = { x: 0, y: 0, r: 0, ground: 0 };
    let placed = -1;

    /** no 発目の花火のまわりに、canvas を置き直す */
    const place = (no: number) => {
      const p = PLAN[no % PLAN.length];
      const w = window.innerWidth;
      const h = window.innerHeight;
      const r = p.r * clamp(Math.min(w / 1280, h / 720), 0.6, 1.7);
      at = { x: p.x * w, y: p.y * h, r, ground: h * 0.9 };
      const left = Math.round(at.x - r * 2.3);
      const top = Math.round(at.y - r * 1.6);
      const cw = Math.round(r * 4.6);
      const ch = Math.max(1, h - top);
      canvas.style.left = `${left}px`;
      canvas.style.top = `${top}px`;
      canvas.style.width = `${cw}px`;
      canvas.style.height = `${ch}px`;
      canvas.width = Math.round(cw * dpr);
      canvas.height = Math.round(ch * dpr);
      // 窓の左上からの px で描けるようにする
      c.setTransform(dpr, 0, 0, dpr, -left * dpr, -top * dpr);
      placed = no;
    };

    const draw = (no: number, q: number) => {
      if (placed !== no) place(no);
      const { kind } = PLAN[no % PLAN.length];
      c.save();
      c.setTransform(1, 0, 0, 1, 0, 0);
      c.clearRect(0, 0, canvas.width, canvas.height);
      c.restore();
      drawRise(c, at.x, at.ground, at.y, (q + RISE) / RISE);
      drawSmoke(c, at.x, at.y, at.r, q);
      const level = drawBurst(c, at.x, at.y, at.r, kind, shells[no % PLAN.length], q);
      shine({ no, x: at.x, color: HANABI[kind].light, level });
    };

    if (still) {
      const once = () => {
        place(0);
        draw(0, STILL_AT);
      };
      once();
      window.addEventListener("resize", once);
      return () => window.removeEventListener("resize", once);
    }

    // 始めてからの秒（窓が前面にないあいだは進めない）
    let t = 0;
    let last = 0;
    let timer = 0;
    const step = () => {
      const now = performance.now();
      t += (now - last) / 1000;
      last = now;
      const { no, q } = hanabiAt(t);
      draw(no, q);
      timer = window.setTimeout(step, nextDraw(q, HANABI[PLAN[no % PLAN.length].kind].life));
    };
    const start = () => {
      window.clearTimeout(timer);
      last = performance.now();
      step();
    };
    const onResize = () => {
      if (placed >= 0) place(placed);
    };
    if (!isIdle()) start();
    const offIdle = onIdleChange((idle) => {
      if (idle) window.clearTimeout(timer);
      else start();
    });
    window.addEventListener("resize", onResize);
    return () => {
      window.clearTimeout(timer);
      offIdle();
      window.removeEventListener("resize", onResize);
      shine({ no: -1, x: 0, color: "transparent", level: 0 });
    };
  }, [still]);

  return (
    <div className="sm-sky" aria-hidden="true">
      <SummerStars />
      <canvas ref={ref} className="sm-hanabi" />
      <SummerHills />
      {!still && (
        <>
          <span className="sm-hotaru" />
          <span className="sm-hotaru h2" />
        </>
      )}
    </div>
  );
}

/** ボードの下の縁側に映る、花火の光。開いたときだけ明るくなる（明るさは opacity だけで変える） */
export function EngawaLight() {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let no = -2;
    return onHanabiLight((light) => {
      const el = ref.current;
      if (!el) return;
      if (light.no !== no) {
        no = light.no;
        el.style.setProperty("--lx", `${Math.round(light.x - el.getBoundingClientRect().left)}px`);
        el.style.setProperty("--lc", light.color);
      }
      el.style.opacity = (light.level * 0.55).toFixed(3);
    });
  }, []);
  return <span ref={ref} className="bd-engawa-light" aria-hidden="true" />;
}
