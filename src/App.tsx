import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "motion/react";
import type { FixRecord } from "./lib/check";
import { TitleBar } from "./components/TitleBar";
import { Activity } from "./routes/Activity";
import { Settings } from "./routes/Settings";
import { Onboarding, ONBOARDING_FLAG } from "./routes/Onboarding";
import { useUI } from "./lib/store";
import { useProofs } from "./lib/useProofs";

export default function App() {
  const view = useUI((s) => s.view);
  const load = useProofs((s) => s.load);
  const [onboarded, setOnboarded] = useState(() => localStorage.getItem(ONBOARDING_FLAG) === "1");

  useEffect(() => {
    invoke("set_onboarding_complete", { complete: onboarded }).catch(() => {});
  }, [onboarded]);

  useEffect(() => {
    if (!onboarded) return;
    void load();
    // Fixes applied from the suggestions panel are recorded here.
    const off = listen<FixRecord>("fix-applied", ({ payload }) => {
      void useProofs.getState().record({ appName: payload.app, before: payload.before, after: payload.after });
    });
    return () => void off.then((f) => f());
  }, [load, onboarded]);

  const replayIntro = () => {
    localStorage.removeItem(ONBOARDING_FLAG);
    setOnboarded(false);
  };

  return (
    <div className="h-full flex flex-col">
      <TitleBar minimal={!onboarded} />
      {!onboarded ? (
        <Onboarding onComplete={() => setOnboarded(true)} />
      ) : (
        <main className="flex-1 overflow-y-auto">
          <AnimatePresence mode="wait">
            <motion.div
              key={view}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
              className="mx-auto max-w-[640px] px-10 pb-16"
            >
              {view === "activity" ? <Activity /> : <Settings onReplayIntro={replayIntro} />}
            </motion.div>
          </AnimatePresence>
        </main>
      )}
    </div>
  );
}
