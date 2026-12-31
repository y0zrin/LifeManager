import type { CSSProperties } from "react";
import { makeLeaves, type FallingLeaf } from "../../lib/momiji";

/** 舞い落ちるもみじ。still では、途中で止まった 1 枚の絵にする */
export function FallingLeaves({ leaves, still }: { leaves: FallingLeaf[]; still: boolean }) {
  return (
    <>
      {leaves.map((l, i) => (
        <span
          key={i}
          className={`au-fall${still ? " still" : ""}`}
          style={{ "--x": `${l.x.toFixed(1)}%`, "--y": `${l.y.toFixed(1)}%`, "--t": `${l.fall.toFixed(1)}s`, "--d": `${l.delay.toFixed(1)}s` } as CSSProperties}
        >
          <span
            className="au-leaf"
            style={{ "--leaf": `var(--au-leaf${l.kind})`, "--s": `${l.size}px`, "--r": `${l.rot}deg`, "--u": `${l.sway.toFixed(1)}s`, "--w": `${l.width}px` } as CSSProperties}
          />
        </span>
      ))}
    </>
  );
}

const LEAVES = makeLeaves(16, 7);

/**
 * オータムの背景: 夕方の空と遠くの山。右上から紅葉の枝が伸び、足もとに落ち葉、そのあいだをもみじが 16 枚舞い落ちる。
 * 絵と動きは App.css の .au-*。still（背景の動きを止めている・スマホ）では、もみじを空中に散らした止まった絵
 */
export function AutumnSky({ still }: { still: boolean }) {
  return (
    <div className="au-sky" aria-hidden="true">
      <span className="au-hills" />
      <span className="au-branch" />
      <span className="au-ground" />
      <FallingLeaves leaves={LEAVES} still={still} />
    </div>
  );
}
