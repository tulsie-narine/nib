import { wordDiff } from "../lib/diff";

/** Inline word diff: removed words struck through, added words highlighted. */
export function DiffRenderer({ before, after }: { before: string; after: string }) {
  const ops = wordDiff(before, after);
  return (
    <span className="text-[14px] leading-[1.7] text-[var(--ink-2)]">
      {ops.map((op, i) => {
        if (/^\s+$/.test(op.text)) return op.kind === "delete" ? null : <span key={i}>{op.text}</span>;
        if (op.kind === "equal") return <span key={i}>{op.text}</span>;
        if (op.kind === "delete")
          return (
            <span key={i} className="line-through decoration-[var(--pen)] decoration-[1.5px] text-[var(--ink-3)] mr-[0.3em]">
              {op.text}
            </span>
          );
        return (
          <span
            key={i}
            className="text-[var(--ink)] font-semibold bg-[var(--ok-soft)] rounded-[4px] px-[3px] -mx-[1px] box-decoration-clone"
          >
            {op.text}
          </span>
        );
      })}
    </span>
  );
}
