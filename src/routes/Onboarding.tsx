import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ArrowRight } from "lucide-react";
import { NibMark } from "../components/NibMark";
import { ApiKeyForm } from "../components/ApiKeyForm";
import { getAiStatus, type AiStatus } from "../lib/ai";

export const ONBOARDING_FLAG = "nib:onboarded";

const ease = [0.22, 1, 0.36, 1] as const;

export function Onboarding({ onComplete }: { onComplete: () => void }) {
  const [step, setStep] = useState<"intro" | "ai">("intro");

  const finish = () => {
    localStorage.setItem(ONBOARDING_FLAG, "1");
    onComplete();
  };

  return (
    <div className="flex-1 flex flex-col">
      <div className="flex-1 grid place-items-center px-12">
        <AnimatePresence mode="wait">
          {step === "intro" ? (
            <Intro key="intro" onNext={() => setStep("ai")} />
          ) : (
            <ConnectAi key="ai" onDone={finish} />
          )}
        </AnimatePresence>
      </div>
      <div className="pb-8 flex justify-center gap-1.5">
        {["intro", "ai"].map((s) => (
          <motion.span
            key={s}
            animate={{ width: s === step ? 18 : 5, opacity: s === step ? 1 : 0.35 }}
            transition={{ duration: 0.35, ease }}
            className="h-[5px] rounded-full bg-[var(--brand)]"
          />
        ))}
      </div>
    </div>
  );
}

const rise = (delay: number) => ({
  initial: { opacity: 0, y: 10 },
  animate: { opacity: 1, y: 0, transition: { duration: 0.6, delay, ease } },
});

function Intro({ onNext }: { onNext: () => void }) {
  return (
    <motion.div exit={{ opacity: 0, y: -8, transition: { duration: 0.2 } }} className="w-full max-w-[520px]">
      <motion.div {...rise(0)}>
        <NibMark size={56} tile />
      </motion.div>
      <motion.h1 {...rise(0.08)} className="display text-[40px] leading-[1.08] mt-7">
        Write anywhere.
        <br />
        <span className="text-[var(--brand)]">Nib</span> catches the rest.
      </motion.h1>
      <motion.p {...rise(0.16)} className="mt-5 text-[14px] text-[var(--ink-2)] max-w-[420px]">
        Nib sits in your tray and reads along as you type, in any app. Spelling and grammar are checked on this PC.
      </motion.p>
      <motion.div {...rise(0.24)}>
        <DemoField />
      </motion.div>
      <motion.button
        {...rise(0.32)}
        onClick={onNext}
        className="mt-9 inline-flex items-center gap-2 h-10 px-5 rounded-[10px] btn-brand text-[13.5px] font-semibold hover:brightness-110 cursor-pointer"
      >
        Continue <ArrowRight size={14} />
      </motion.button>
    </motion.div>
  );
}

/** A pretend text field that gets marked, then fixed, on a loop. */
function DemoField() {
  const [fixed, setFixed] = useState(false);
  useEffect(() => {
    const t = setInterval(() => setFixed((f) => !f), 2600);
    return () => clearInterval(t);
  }, []);
  const mark = (wrong: string, right: string) =>
    fixed ? (
      <motion.span key={right} initial={{ opacity: 0 }} animate={{ opacity: 1 }} className="text-[var(--ink)] font-semibold">
        {right}
      </motion.span>
    ) : (
      <span className="underline decoration-[var(--pen)] decoration-2 underline-offset-[5px]">{wrong}</span>
    );
  return (
    <div className="relative mt-8 rounded-xl border border-[var(--rule)] bg-[var(--sheet)] pl-4 pr-12 py-3.5 text-[14px] text-[var(--ink-2)] shadow-[var(--shadow)]">
      {mark("Their", "They're")} going {mark("too", "to")} the store {mark("tommorow", "tomorrow")}.
      <span className="absolute right-3 bottom-3 h-6 w-6 grid place-items-center">
        <AnimatePresence mode="wait">
          {fixed ? (
            <motion.span
              key="ok"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="h-[16px] w-[16px] rounded-full bg-[var(--brand)] grid place-items-center ring-[1.5px] ring-white shadow-[0_1px_3px_rgb(16_24_40/0.3)]"
            >
              <svg width="8" height="8" viewBox="220 260 500 520" aria-hidden>
                <path d="M276 744 V 520 C 276 392 360 316 468 316 C 576 316 660 392 660 520 V 744" fill="none" stroke="#fff" strokeWidth="150" strokeLinecap="round" />
              </svg>
            </motion.span>
          ) : (
            <motion.span
              key="n"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="h-[18px] min-w-[18px] px-[4px] rounded-full bg-[var(--pen)] text-white text-[10.5px] font-bold grid place-items-center ring-[1.5px] ring-white shadow-[0_1px_3px_rgb(16_24_40/0.35)]"
            >
              3
            </motion.span>
          )}
        </AnimatePresence>
      </span>
    </div>
  );
}

function ConnectAi({ onDone }: { onDone: () => void }) {
  const [status, setStatus] = useState<AiStatus | null>(null);
  useEffect(() => {
    void getAiStatus().then(setStatus);
  }, []);
  return (
    <motion.div
      initial={{ opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0, transition: { duration: 0.5, ease } }}
      exit={{ opacity: 0, y: -8, transition: { duration: 0.2 } }}
      className="w-full max-w-[520px]"
    >
      <h1 className="display text-[34px] leading-[1.1]">
        Add an AI <span className="text-[var(--ink-3)]">(optional)</span>
      </h1>
      <p className="mt-4 mb-8 text-[14px] text-[var(--ink-2)] max-w-[440px]">
        Connect Claude or ChatGPT to rewrite a whole field in one click. You can skip this; checking works without it.
      </p>
      {status?.configured ? (
        <>
          <p className="text-[13px] text-[var(--ink-2)]">
            <span className="inline-block h-2 w-2 rounded-full bg-[var(--ok)] mr-2" />
            Connected to {status.provider_label}
            {status.key_hint ? <span className="text-[var(--ink-3)]"> · {status.key_hint}</span> : null}
          </p>
          <button
            onClick={onDone}
            className="mt-8 inline-flex items-center gap-2 h-10 px-5 rounded-[10px] btn-brand text-[13.5px] font-semibold hover:brightness-110 cursor-pointer"
          >
            Start writing <ArrowRight size={14} />
          </button>
        </>
      ) : (
        <>
          <ApiKeyForm onSaved={onDone} />
          <button
            onClick={onDone}
            className="mt-8 text-[13px] font-medium text-[var(--brand)] hover:underline cursor-pointer"
          >
            Skip for now →
          </button>
        </>
      )}
    </motion.div>
  );
}
