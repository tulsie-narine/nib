import { useMemo, useState } from "react";
import { motion } from "motion/react";
import { Check, Copy } from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { Proof } from "../lib/db";
import { useProofs } from "../lib/useProofs";
import { DiffRenderer } from "../components/DiffRenderer";

const DAY = 86_400_000;

const startOfDay = (d: Date) => {
  const x = new Date(d);
  x.setHours(0, 0, 0, 0);
  return x.getTime();
};

function dayLabel(ts: number) {
  const today = startOfDay(new Date());
  if (ts === today) return "Today";
  if (ts === today - DAY) return "Yesterday";
  return new Date(ts).toLocaleDateString([], { weekday: "long", month: "short", day: "numeric" });
}

const fmtTime = (d: Date) => d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

export function Activity() {
  const proofs = useProofs((s) => s.proofs);
  const done = useMemo(() => proofs.filter((p) => p.status === "success"), [proofs]);

  const groups = useMemo(() => {
    const m = new Map<number, Proof[]>();
    for (const p of done) {
      const k = startOfDay(p.ts);
      m.set(k, [...(m.get(k) ?? []), p]);
    }
    return [...m.entries()];
  }, [done]);

  const todayStart = startOfDay(new Date());
  const today = done.filter((p) => p.ts.getTime() >= todayStart);
  const week = done.filter((p) => p.ts.getTime() >= todayStart - 6 * DAY);
  const apps = new Set(week.map((p) => p.sourceApp));

  return (
    <div className="pt-9">
      <h1 className="display text-[30px] leading-tight">
        {today.length === 0 ? "You're all set" : "Nice work today"}
      </h1>
      <p className="mt-1 text-[14px] text-[var(--ink-2)]">
        {done.length === 0
          ? "Type anywhere. Nib checks as you go and marks what needs a look."
          : "Everything Nib has fixed for you, newest first."}
      </p>

      {done.length > 0 && (
        <div className="mt-6 grid grid-cols-3 gap-3">
          <Stat value={today.length} label="Fixes today" accent />
          <Stat value={week.length} label="This week" />
          <Stat value={apps.size} label={apps.size === 1 ? "App" : "Apps"} />
        </div>
      )}

      {done.length === 0 && <EmptyHint />}

      {groups.map(([day, items], gi) => (
        <motion.section
          key={day}
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.35, delay: Math.min(gi, 4) * 0.05, ease: [0.22, 1, 0.36, 1] }}
          className="mt-8"
        >
          <h2 className="text-[13px] font-semibold text-[var(--ink-2)] mb-2.5 px-1">{dayLabel(day)}</h2>
          <ul className="rounded-2xl bg-[var(--sheet)] border border-[var(--rule)] shadow-[var(--shadow-sm)] divide-y divide-[var(--rule-2)] overflow-hidden">
            {items.map((p) => (
              <FixRow key={p.id} proof={p} />
            ))}
          </ul>
        </motion.section>
      ))}
    </div>
  );
}

function Stat({ value, label, accent }: { value: number; label: string; accent?: boolean }) {
  return (
    <div className="rounded-2xl bg-[var(--sheet)] border border-[var(--rule)] shadow-[var(--shadow-sm)] px-4 py-3.5">
      <div
        className={`display text-[26px] leading-none tabular-nums ${accent ? "text-[var(--brand)]" : "text-[var(--ink)]"}`}
      >
        {value}
      </div>
      <div className="mt-1.5 text-[12px] text-[var(--ink-2)]">{label}</div>
    </div>
  );
}

function FixRow({ proof }: { proof: Proof }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  return (
    <li>
      <button
        onClick={() => setOpen((v) => !v)}
        className="w-full text-left flex items-start gap-4 px-4 py-3 hover:bg-[#fafbfc] transition-colors cursor-pointer"
      >
        <span className={`flex-1 min-w-0 ${open ? "" : "line-clamp-2"}`}>
          <DiffRenderer before={proof.before} after={proof.after} />
        </span>
        <span className="shrink-0 flex flex-col items-end gap-1 pt-[2px]">
          <span className="text-[11px] font-medium text-[var(--ink-2)] bg-[var(--paper)] rounded-md px-1.5 py-[1px]">
            {proof.sourceApp}
          </span>
          <span className="text-[11px] text-[var(--ink-3)] tabular-nums">{fmtTime(proof.ts)}</span>
        </span>
      </button>
      {open && (
        <motion.div initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} className="overflow-hidden">
          <div className="mx-4 mb-3 rounded-xl bg-[var(--paper)] px-3.5 py-3 flex items-start gap-3">
            <p className="selectable flex-1 text-[13px] text-[var(--ink)] whitespace-pre-wrap">{proof.after}</p>
            <button
              onClick={async () => {
                await writeText(proof.after);
                setCopied(true);
                setTimeout(() => setCopied(false), 1200);
              }}
              className="shrink-0 inline-flex items-center gap-1.5 text-[12px] font-medium text-[var(--brand)] px-2 py-1 rounded-md hover:bg-[var(--brand-soft)] cursor-pointer"
            >
              {copied ? <Check size={12} /> : <Copy size={12} />}
              {copied ? "Copied" : "Copy"}
            </button>
          </div>
        </motion.div>
      )}
    </li>
  );
}

/** Shows what the badge looks like, so people know what to look for. */
function EmptyHint() {
  return (
    <div className="mt-7 rounded-2xl bg-[var(--sheet)] border border-[var(--rule)] shadow-[var(--shadow-sm)] p-6">
      <div className="relative rounded-xl border border-[var(--rule)] bg-[var(--sheet)] px-4 py-3.5 pr-12 text-[14px] text-[var(--ink-2)] shadow-[var(--shadow-sm)]">
        Their going{" "}
        <span className="underline decoration-[var(--pen)] decoration-2 underline-offset-[5px]">too</span> the store
        tomorrow.
        <span className="absolute right-3 bottom-3 h-[18px] min-w-[18px] px-[5px] rounded-full bg-[var(--pen)] text-white text-[11px] font-bold grid place-items-center">
          2
        </span>
      </div>
      <p className="mt-4 text-[13px] text-[var(--ink-2)]">
        Look for the small count in the corner of whatever you're typing in. Click it to review each suggestion and
        fix it in place.
      </p>
    </div>
  );
}
