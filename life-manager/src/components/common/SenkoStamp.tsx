import { useEffect, useRef } from "react";
import { drawSenko, SENKO, SENKO_LIFE, shadeAlpha, wordAlpha } from "../../lib/senko";
import { tr } from "../../lib/i18n";

/** サマーのテーマでタスクを終えたとき: 線香花火の玉がふくらみ、火花が散り、弱くなって落ちる。下に「おつかれさま」。一度だけ */
export function SenkoStamp() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const shade = useRef<HTMLSpanElement>(null);
  const word = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const el = canvas.current;
    const c = el?.getContext("2d");
    if (!el || !c) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    el.width = SENKO.w * dpr;
    el.height = SENKO.h * dpr;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    const from = performance.now();
    let raf = 0;
    const step = (now: number) => {
      const t = Math.max(0, (now - from) / 1000);
      drawSenko(c, t);
      if (shade.current) shade.current.style.opacity = shadeAlpha(t).toFixed(3);
      if (word.current) word.current.style.opacity = wordAlpha(t).toFixed(3);
      if (t < SENKO_LIFE) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, []);
  return (
    <div className="cel-senko" style={{ width: SENKO.w, height: SENKO.h, left: -SENKO.x, top: -SENKO.y }}>
      <span ref={shade} className="cel-senko-shade" />
      <canvas ref={canvas} aria-hidden="true" />
      <span ref={word} className="cel-senko-word">{tr("おつかれさま")}</span>
    </div>
  );
}
