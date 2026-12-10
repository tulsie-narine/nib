import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { Minus, Settings2, X } from "lucide-react";
import { NibMark } from "./NibMark";
import { getCheckerPrefs, setCheckingEnabled } from "../lib/check";
import { useUI } from "../lib/store";

/** Custom title bar: drag area, the mark, checking status, settings, window buttons. */
export function TitleBar({ minimal = false }: { minimal?: boolean }) {
  const view = useUI((s) => s.view);
  const setView = useUI((s) => s.setView);
  const win = getCurrentWindow();

  return (
    <header
      data-tauri-drag-region
      className="h-12 shrink-0 flex items-center gap-2 pl-4 pr-1.5 bg-[var(--sheet)] border-b border-[var(--rule)]"
    >
      <button
        onClick={() => setView("activity")}
        className="flex items-center gap-2 cursor-pointer rounded-md"
        aria-label="Activity"
      >
        <NibMark size={22} tile />
        <span className="text-[15px] font-bold tracking-[-0.02em]">Nib</span>
      </button>

      <div data-tauri-drag-region className="flex-1 h-full" />

      {!minimal && <CheckingPill />}

      {!minimal && (
      <button
        onClick={() => setView(view === "settings" ? "activity" : "settings")}
        className={`h-8 w-8 grid place-items-center rounded-lg cursor-pointer transition-colors ${
          view === "settings"
            ? "bg-[var(--brand-soft)] text-[var(--brand)]"
            : "text-[var(--ink-2)] hover:text-[var(--ink)] hover:bg-[var(--paper)]"
        }`}
        aria-label="Settings"
      >
        <Settings2 size={15} strokeWidth={1.75} />
      </button>
      )}

      {!minimal && <div className="w-px h-4 bg-[var(--rule)] mx-1" />}

      <button
        onClick={() => void win.minimize()}
        className="h-8 w-9 grid place-items-center rounded-lg text-[var(--ink-3)] hover:text-[var(--ink)] hover:bg-[var(--paper)] cursor-pointer"
        aria-label="Minimize"
      >
        <Minus size={14} />
      </button>
      <button
        onClick={() => void win.close()}
        className="h-8 w-9 grid place-items-center rounded-lg text-[var(--ink-3)] hover:text-white hover:bg-[#c42b1c] cursor-pointer"
        aria-label="Close to tray"
        title="Close to tray"
      >
        <X size={14} />
      </button>
    </header>
  );
}

/** "Checking" / "Paused" — click to toggle. Kept in sync with the tray menu. */
function CheckingPill() {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => {
    void getCheckerPrefs().then((p) => setOn(p.enabled));
    const off = listen<boolean>("checking-enabled", (e) => setOn(e.payload));
    return () => void off.then((f) => f());
  }, []);
  if (on === null) return null;
  return (
    <button
      onClick={async () => {
        await setCheckingEnabled(!on);
        setOn(!on);
      }}
      title={on ? "Pause checking" : "Resume checking"}
      className={`h-7 inline-flex items-center gap-2 pl-2.5 pr-3 rounded-full text-[12px] font-medium cursor-pointer transition-colors ${
        on ? "bg-[var(--ok-soft)] text-[#137a44] hover:brightness-95" : "bg-[var(--paper)] text-[var(--ink-2)] hover:text-[var(--ink)]"
      }`}
    >
      <span className="relative grid place-items-center h-2 w-2">
        {on && (
          <span className="absolute inset-0 rounded-full bg-[var(--ok)] opacity-40 animate-ping [animation-duration:2.4s]" />
        )}
        <span className={`h-2 w-2 rounded-full ${on ? "bg-[var(--ok)]" : "bg-[var(--ink-3)]"}`} />
      </span>
      {on ? "Checking" : "Paused"}
    </button>
  );
}
