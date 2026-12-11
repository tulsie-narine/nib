import { useEffect, useMemo, useRef, useState } from "react";
import { motion } from "motion/react";
import { ArrowLeft, BookPlus, Check, ChevronLeft, ChevronRight, Loader2, RotateCw, Sparkles, X } from "lucide-react";
import { getStyle, rewrite, type RewriteMode, type Style } from "../lib/api";
import { DiffRenderer } from "./DiffRenderer";
import {
  applyFix,
  getCheckerPrefs,
  ignoreIssue,
  recordFix,
  replaceFieldText,
  setDictionary,
  togglePanel,
  useSnapshot,
  type Issue,
  type Snapshot,
} from "../lib/check";

/*
 * The panel is a proof page: the field's own text, marked up the way a copy
 * editor marks a manuscript — the wrong word struck through, the correction
 * written small above it. Click a mark to select it; the dock below explains
 * it and offers the alternatives.
 */

type Category = "correctness" | "clarity";

const CORRECTNESS =
  /spell|typo|grammar|agreement|punct|capital|usage|malaprop|eggcorn|word ?choice|boundary|nonstandard|miss/i;
const categoryOf = (i: Issue): Category => (CORRECTNESS.test(i.kind) ? "correctness" : "clarity");
const COLOR: Record<Category, string> = { correctness: "var(--pen)", clarity: "var(--clarity)" };
const SOFT: Record<Category, string> = { correctness: "var(--pen-soft)", clarity: "var(--clarity-soft)" };

export function SuggestionPanel() {
  const snap = useSnapshot();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState(0);
  const [ai, setAi] = useState<AiDraft | null>(null);
  const request = useRef(0);

  const issues = useMemo(() => [...(snap?.issues ?? [])].sort((a, b) => a.start - b.start), [snap]);
  const current = issues[Math.min(selected, issues.length - 1)];

  // A new check can shrink the list; keep the selection in range.
  useEffect(() => {
    if (selected >= issues.length) setSelected(Math.max(0, issues.length - 1));
  }, [issues.length, selected]);

  async function run(key: string, fn: () => Promise<unknown>) {
    setBusy(key);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  }

  const apply = (s: Snapshot, issue: Issue, replacement: string) =>
    run(`fix-${issue.id}`, async () => {
      await applyFix(s.id, issue.id, replacement);
      await recordFix({ app: s.app, before: issue.original, after: replacement });
    });

  const addWord = (issue: Issue) =>
    run(`dict-${issue.id}`, async () => {
      const prefs = await getCheckerPrefs();
      const word = issue.original.trim();
      if (!prefs.dictionary.includes(word)) await setDictionary([...prefs.dictionary, word]);
    });

  /** Ask for a rewrite of the field as it is now; newer requests win. */
  async function draft(s: Snapshot, mode: RewriteMode) {
    const id = ++request.current;
    setError(null);
    setAi({ mode, source: s.text, text: null, error: null });
    try {
      const text = await rewrite({ appName: s.app, text: s.text, mode });
      if (request.current === id) setAi({ mode, source: s.text, text, error: null });
    } catch (e) {
      if (request.current === id)
        setAi({ mode, source: s.text, text: null, error: e instanceof Error ? e.message : String(e) });
    }
  }

  const closeDraft = () => {
    request.current++;
    setAi(null);
  };

  const acceptDraft = (s: Snapshot, d: AiDraft) =>
    run("ai-accept", async () => {
      if (d.text === null) return;
      await replaceFieldText(s.id, d.text);
      await recordFix({ app: s.app, before: d.source, after: d.text });
      closeDraft();
    });

  const counts = { correctness: 0, clarity: 0 };
  for (const i of issues) counts[categoryOf(i)]++;

  return (
    <div className="h-screen w-screen p-2">
      <div className="h-full flex flex-col rounded-[18px] bg-[var(--sheet)] border border-[var(--rule)] shadow-[var(--shadow-lg)] overflow-hidden">
        {/* Header */}
        <header className="flex items-center gap-3 pl-4 pr-2 h-12 shrink-0">
          <div className="flex items-baseline gap-2">
            <span className="text-[15px] font-bold tracking-[-0.01em]">
              {ai ? "AI rewrite" : issues.length === 0 ? "All clear" : `${issues.length} to fix`}
            </span>
            {snap && <span className="text-[11.5px] text-[var(--ink-3)]">{snap.app}</span>}
          </div>
          <span className="flex-1" />
          {(["correctness", "clarity"] as const).map(
            (c) =>
              !ai && counts[c] > 0 && (
                <span key={c} className="inline-flex items-center gap-1 text-[11.5px] text-[var(--ink-2)] tabular-nums" title={c}>
                  <span className="h-[7px] w-[7px] rounded-full" style={{ background: COLOR[c] }} />
                  {counts[c]}
                </span>
              ),
          )}
          <button
            onClick={() => void togglePanel(false)}
            className="h-8 w-8 grid place-items-center rounded-full text-[var(--ink-3)] hover:text-[var(--ink)] hover:bg-[var(--paper)] cursor-pointer"
            aria-label="Close"
          >
            <X size={15} />
          </button>
        </header>

        {snap && ai ? (
          <RewritePreview
            draft={ai}
            stale={ai.source !== snap.text}
            accepting={busy === "ai-accept"}
            error={error}
            onMode={(m) => void draft(snap, m)}
            onRetry={() => void draft(snap, ai.mode)}
            onAccept={() => void acceptDraft(snap, ai)}
            onClose={closeDraft}
          />
        ) : (
        <>
        {/* The proof page */}
        <div className="flex-1 overflow-y-auto px-2">
          {snap && issues.length > 0 ? (
            <div className="rounded-xl bg-[var(--paper)] px-4 py-3 min-h-full">
              <Proof
                text={snap.text}
                issues={issues}
                selected={current}
                onSelect={(i) => setSelected(issues.indexOf(i))}
              />
            </div>
          ) : (
            <AllClear hasField={!!snap} />
          )}
        </div>

        {error && (
          <p className="mx-3 mt-2 px-3 py-2 rounded-lg bg-[var(--pen-soft)] text-[12px] leading-snug text-[var(--pen)]">
            {error}
          </p>
        )}

        {/* Dock: the selected mark */}
        {snap && current && (
          <Dock
            key={`${current.start}-${current.message}`}
            issue={current}
            index={issues.indexOf(current)}
            total={issues.length}
            busy={busy}
            onPrev={() => setSelected((i) => (i - 1 + issues.length) % issues.length)}
            onNext={() => setSelected((i) => (i + 1) % issues.length)}
            onApply={(r) => void apply(snap, current, r)}
            onIgnore={() => void run(`ign-${current.id}`, () => ignoreIssue(snap.id, current.id))}
            onAddWord={() => void addWord(current)}
          />
        )}

        {snap && (
          <div className="px-3 pb-3 pt-1">
            <button
              disabled={busy !== null}
              onClick={() => void draft(snap, "polish")}
              title="Sends this field's text to your AI provider and shows the rewrite before changing anything."
              className="w-full h-8 inline-flex items-center justify-center gap-1.5 rounded-full text-[12px] font-semibold text-[var(--ink-2)] hover:text-[var(--brand)] hover:bg-[var(--brand-soft)] cursor-pointer disabled:opacity-50 transition-colors"
            >
              <Sparkles size={13} />
              Rewrite the whole message with AI
            </button>
          </div>
        )}
        </>
        )}
      </div>
    </div>
  );
}

// ─── AI rewrite preview ──────────────────────────────────────────────────────

type AiDraft = {
  mode: RewriteMode;
  /** The field's text the rewrite was made from. */
  source: string;
  /** null while the request is running or after it failed. */
  text: string | null;
  error: string | null;
};

const TONE_LABEL: Record<Style["tone"], string> = { work_chat: "Work chat", formal: "Formal", casual: "Casual" };
const LENGTH_LABEL: Record<Style["length"], string> = { shorter: "shorter", same: "same length" };

function RewritePreview({
  draft,
  stale,
  accepting,
  error,
  onMode,
  onRetry,
  onAccept,
  onClose,
}: {
  draft: AiDraft;
  stale: boolean;
  accepting: boolean;
  error: string | null;
  onMode: (m: RewriteMode) => void;
  onRetry: () => void;
  onAccept: () => void;
  onClose: () => void;
}) {
  const [showChanges, setShowChanges] = useState(false);
  const [style, setStyleState] = useState<Style | null>(null);
  useEffect(() => {
    void getStyle().then(setStyleState).catch(() => {});
  }, []);

  const loading = draft.text === null && draft.error === null;
  const unchanged = draft.text !== null && draft.text.trim() === draft.source.trim();

  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.18 }}
      className="flex-1 min-h-0 flex flex-col px-2 pb-3"
    >
      {/* Mode */}
      <div className="flex items-center gap-2 px-1 pb-2">
        <button
          onClick={onClose}
          aria-label="Back to suggestions"
          className="h-7 w-7 grid place-items-center rounded-full text-[var(--ink-3)] hover:text-[var(--ink)] hover:bg-[var(--paper)] cursor-pointer"
        >
          <ArrowLeft size={14} />
        </button>
        <div className="inline-flex p-[3px] rounded-full bg-[var(--paper)]">
          {(["polish", "fix"] as const).map((m) => (
            <button
              key={m}
              onClick={() => m !== draft.mode && onMode(m)}
              className={`h-6 px-3 rounded-full text-[12px] font-semibold cursor-pointer transition-colors ${
                draft.mode === m ? "bg-[var(--sheet)] text-[var(--ink)] shadow-[0_1px_2px_rgb(0_0_0/0.08)]" : "text-[var(--ink-2)] hover:text-[var(--ink)]"
              }`}
            >
              {m === "polish" ? "Polish" : "Fix only"}
            </button>
          ))}
        </div>
        <span className="flex-1" />
        {draft.mode === "polish" && style && (
          <span className="text-[11px] text-[var(--ink-3)] truncate" title="Change the tone in Nib's Settings">
            {TONE_LABEL[style.tone]} · {LENGTH_LABEL[style.length]}
          </span>
        )}
      </div>

      {/* The rewrite */}
      <div className="flex-1 min-h-0 overflow-y-auto rounded-xl bg-[var(--paper)] px-4 py-3">
        {loading ? (
          <div className="space-y-2.5 pt-1" aria-label="Writing">
            {[92, 100, 64].map((w, i) => (
              <motion.div
                key={i}
                className="h-3 rounded-full bg-[var(--rule)]"
                style={{ width: `${w}%` }}
                animate={{ opacity: [0.45, 1, 0.45] }}
                transition={{ duration: 1.4, repeat: Infinity, delay: i * 0.15 }}
              />
            ))}
            <p className="pt-1 text-[12px] text-[var(--ink-3)]">
              {draft.mode === "polish" ? "Rewriting in your style…" : "Fixing grammar and spelling…"}
            </p>
          </div>
        ) : draft.error ? (
          <p className="text-[12.5px] leading-snug text-[var(--pen)]">{draft.error}</p>
        ) : showChanges ? (
          <DiffRenderer before={draft.source} after={draft.text ?? ""} />
        ) : (
          <p className="selectable text-[14px] leading-[1.65] text-[var(--ink)] whitespace-pre-wrap break-words">
            {draft.text}
          </p>
        )}
      </div>

      {(error || stale || unchanged) && !loading && (
        <p
          className={`mt-2 px-3 py-2 rounded-lg text-[12px] leading-snug ${
            error || stale ? "bg-[var(--pen-soft)] text-[var(--pen)]" : "bg-[var(--ok-soft)] text-[var(--ok)]"
          }`}
        >
          {error ?? (stale ? "The message changed since this rewrite. Try again to include your edits." : "Already reads well. Nothing to change.")}
        </p>
      )}

      {/* Actions */}
      <div className="mt-2.5 flex items-center gap-1.5">
        <button
          disabled={loading || !!draft.error || stale || unchanged || accepting}
          onClick={onAccept}
          className="h-9 px-4 shrink-0 whitespace-nowrap rounded-full btn-brand text-[13px] font-semibold cursor-pointer hover:brightness-110 disabled:opacity-40 disabled:cursor-default inline-flex items-center gap-1.5"
        >
          {accepting ? <Loader2 size={13} className="animate-spin" /> : <Check size={14} strokeWidth={2.5} />}
          Accept
        </button>
        <button
          disabled={loading || accepting}
          onClick={onRetry}
          className="h-9 px-2.5 shrink-0 whitespace-nowrap rounded-full text-[12.5px] font-semibold text-[var(--ink-2)] hover:text-[var(--ink)] hover:bg-[var(--paper)] cursor-pointer disabled:opacity-40 inline-flex items-center gap-1.5"
        >
          <RotateCw size={13} /> Try again
        </button>
        <span className="flex-1" />
        {draft.text !== null && !unchanged && (
          <button
            onClick={() => setShowChanges((v) => !v)}
            className="h-9 px-1 shrink-0 whitespace-nowrap text-[12px] font-medium text-[var(--brand)] hover:underline cursor-pointer"
          >
            {showChanges ? "Hide changes" : "Changes"}
          </button>
        )}
      </div>
    </motion.div>
  );
}

// ─── Proof page ──────────────────────────────────────────────────────────────

type Run = { kind: "text"; text: string } | { kind: "gap" } | { kind: "mark"; issue: Issue };

/** Split the text into plain runs and marks, folding long unmarked stretches. */
function toRuns(text: string, issues: Issue[]): Run[] {
  const chars = Array.from(text); // issue offsets count characters
  const KEEP = 56;
  const runs: Run[] = [];
  let at = 0;
  const plain = (from: number, to: number, first: boolean, last: boolean) => {
    if (to <= from) return;
    const len = to - from;
    if (len <= KEEP * 2 + 20) return runs.push({ kind: "text", text: chars.slice(from, to).join("") });
    if (!first) runs.push({ kind: "text", text: trimRight(chars.slice(from, from + KEEP).join("")) });
    runs.push({ kind: "gap" });
    if (!last) runs.push({ kind: "text", text: trimLeft(chars.slice(to - KEEP, to).join("")) });
  };
  for (const issue of issues) {
    if (issue.start < at) continue; // overlaps the previous mark
    plain(at, issue.start, at === 0, false);
    runs.push({ kind: "mark", issue });
    at = issue.end;
  }
  plain(at, chars.length, false, true);
  return runs;
}

const trimRight = (s: string) => s.replace(/\s+\S*$/, " ");
const trimLeft = (s: string) => s.replace(/^\S*\s+/, " ");

function Proof({
  text,
  issues,
  selected,
  onSelect,
}: {
  text: string;
  issues: Issue[];
  selected?: Issue;
  onSelect: (i: Issue) => void;
}) {
  const runs = useMemo(() => toRuns(text, issues), [text, issues]);
  return (
    <p className="text-[14.5px] leading-[2.35] text-[var(--ink)] whitespace-pre-wrap break-words">
      {runs.map((r, i) =>
        r.kind === "text" ? (
          <span key={i}>{r.text}</span>
        ) : r.kind === "gap" ? (
          <span key={i} className="mx-1 text-[var(--ink-3)] tracking-[0.2em]">
            ···
          </span>
        ) : (
          <Mark key={i} issue={r.issue} active={r.issue === selected} onClick={() => onSelect(r.issue)} />
        ),
      )}
    </p>
  );
}

/** One mark: the original struck through, the correction written above it. */
function Mark({ issue, active, onClick }: { issue: Issue; active: boolean; onClick: () => void }) {
  const cat = categoryOf(issue);
  const fix = issue.fixes[0];
  const removal = fix && fix.replacement.trim() === "";
  return (
    <button
      onClick={onClick}
      className="relative inline cursor-pointer rounded-[5px] px-[2px] -mx-[2px] transition-colors"
      style={{ background: active ? SOFT[cat] : undefined }}
    >
      <ruby className="[ruby-position:over]">
        <span
          className={fix ? "line-through decoration-[1.5px] text-[var(--ink-3)]" : "underline decoration-wavy underline-offset-4"}
          style={{ textDecorationColor: COLOR[cat] }}
        >
          {issue.original || "‸"}
        </span>
        <rt
          className="text-[10.5px] font-bold tracking-[0.01em] leading-none pb-[1px] select-none"
          style={{ color: removal ? COLOR[cat] : "var(--brand)" }}
        >
          {fix ? (removal ? "delete" : fix.label) : "?"}
        </rt>
      </ruby>
    </button>
  );
}

// ─── Dock ────────────────────────────────────────────────────────────────────

function Dock({
  issue,
  index,
  total,
  busy,
  onPrev,
  onNext,
  onApply,
  onIgnore,
  onAddWord,
}: {
  issue: Issue;
  index: number;
  total: number;
  busy: string | null;
  onPrev: () => void;
  onNext: () => void;
  onApply: (replacement: string) => void;
  onIgnore: () => void;
  onAddWord: () => void;
}) {
  const cat = categoryOf(issue);
  const applying = busy === `fix-${issue.id}`;
  return (
    <motion.section
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.18 }}
      className="mx-2 mt-2 rounded-xl border border-[var(--rule)] bg-[var(--sheet)] px-3.5 pt-3 pb-3 shadow-[var(--shadow-sm)]"
    >
      <div className="flex items-center gap-2 text-[11.5px]">
        <span className="h-[7px] w-[7px] rounded-full" style={{ background: COLOR[cat] }} />
        <span className="font-semibold text-[var(--ink-2)]">{issue.kind}</span>
        <span className="flex-1" />
        {total > 1 && (
          <span className="inline-flex items-center gap-0.5 text-[var(--ink-3)] tabular-nums">
            <NavBtn onClick={onPrev} label="Previous">
              <ChevronLeft size={14} />
            </NavBtn>
            {index + 1} / {total}
            <NavBtn onClick={onNext} label="Next">
              <ChevronRight size={14} />
            </NavBtn>
          </span>
        )}
      </div>

      <p className="mt-1.5 text-[12.5px] leading-snug text-[var(--ink-2)]">{issue.message}</p>

      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        {issue.fixes.map((f, fi) => (
          <button
            key={f.label}
            disabled={busy !== null}
            onClick={() => onApply(f.replacement)}
            className={`h-8 px-3.5 rounded-full text-[13px] font-semibold cursor-pointer disabled:opacity-50 transition ${
              fi === 0
                ? "btn-brand hover:brightness-110"
                : "text-[var(--ink)] shadow-[inset_0_0_0_1px_var(--rule)] hover:shadow-[inset_0_0_0_1px_var(--ink-3)]"
            }`}
          >
            {applying && fi === 0 ? <Loader2 size={13} className="animate-spin" /> : f.label || "Delete"}
          </button>
        ))}
      </div>

      <div className="mt-2 flex items-center gap-1 -ml-2">
        <TextBtn onClick={onIgnore} disabled={busy !== null}>
          <X size={12} /> Dismiss
        </TextBtn>
        {issue.kind === "Spelling" && (
          <TextBtn onClick={onAddWord} disabled={busy !== null}>
            <BookPlus size={12} /> Add to dictionary
          </TextBtn>
        )}
      </div>
    </motion.section>
  );
}

function NavBtn({ onClick, label, children }: { onClick: () => void; label: string; children: React.ReactNode }) {
  return (
    <button
      onClick={onClick}
      aria-label={label}
      className="h-6 w-6 grid place-items-center rounded-full hover:bg-[var(--paper)] hover:text-[var(--ink)] cursor-pointer"
    >
      {children}
    </button>
  );
}

function TextBtn({
  onClick,
  disabled,
  children,
}: {
  onClick: () => void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="h-7 px-2 inline-flex items-center gap-1 rounded-full text-[12px] font-medium text-[var(--ink-2)] hover:text-[var(--ink)] hover:bg-[var(--paper)] cursor-pointer disabled:opacity-40"
    >
      {children}
    </button>
  );
}

function AllClear({ hasField }: { hasField: boolean }) {
  return (
    <div className="h-full grid place-items-center text-center px-6">
      <div>
        <div className="mx-auto h-12 w-12 rounded-full bg-[var(--ok-soft)] grid place-items-center">
          <Check size={22} strokeWidth={2.5} className="text-[var(--ok)]" />
        </div>
        <p className="mt-3 text-[15px] font-bold">{hasField ? "Nothing to fix" : "Nothing to check"}</p>
        <p className="mt-1 text-[12.5px] text-[var(--ink-2)]">
          {hasField ? "This field reads well." : "Click into a text field to check it."}
        </p>
      </div>
    </div>
  );
}
