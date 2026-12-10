import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

export type Fix = { label: string; replacement: string };

export type Issue = {
  id: number;
  start: number;
  end: number;
  kind: string;
  message: string;
  original: string;
  fixes: Fix[];
};

export type Snapshot = {
  id: number;
  app: string;
  text: string;
  issues: Issue[];
};

export type CheckerPrefs = { enabled: boolean; dictionary: string[] };

/** Live result for the field the user is typing in; null when none. */
export function useSnapshot(): Snapshot | null {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  useEffect(() => {
    void invoke<Snapshot | null>("get_check_state").then(setSnap);
    const offs = [
      listen<Snapshot>("check-update", (e) => setSnap(e.payload)),
      listen("check-clear", () => setSnap(null)),
    ];
    return () => offs.forEach((p) => void p.then((off) => off()));
  }, []);
  return snap;
}

export const applyFix = (id: number, issueId: number, replacement: string) =>
  invoke<void>("apply_fix", { id, issueId, replacement });

export const ignoreIssue = (id: number, issueId: number) =>
  invoke<void>("ignore_issue", { id, issueId });

export const replaceFieldText = (id: number, text: string) =>
  invoke<void>("replace_field_text", { id, text });

export const togglePanel = (open?: boolean) => invoke<void>("toggle_panel", { open });

export const getCheckerPrefs = () => invoke<CheckerPrefs>("get_checker_prefs");

export const setCheckingEnabled = (enabled: boolean) =>
  invoke<void>("set_checking_enabled", { enabled });

export const setDictionary = (words: string[]) => invoke<void>("set_dictionary", { words });

/** Tell the main window to add an applied fix to history. */
export type FixRecord = { app: string; before: string; after: string };
export const recordFix = (r: FixRecord) => emit("fix-applied", r);
