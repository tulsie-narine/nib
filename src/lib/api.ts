import { invoke } from "@tauri-apps/api/core";

/** "polish" rewrites in the user's style; "fix" corrects grammar only. */
export type RewriteMode = "polish" | "fix";

export type Tone = "work_chat" | "formal" | "casual";
export type Length = "shorter" | "same";
export type Style = { tone: Tone; length: Length; notes: string };

export const MAX_STYLE_NOTES = 500;

/** Ask the AI provider for a rewrite. Doesn't touch the field. */
export async function rewrite(req: { appName: string; text: string; mode: RewriteMode }): Promise<string> {
  const out = await invoke<string>("rewrite_text", { text: req.text, appName: req.appName, mode: req.mode });
  if (!out?.trim()) throw new Error("The AI returned an empty rewrite. Try again.");
  return out;
}

export const getStyle = () => invoke<Style>("get_style");
export const setStyle = (style: Style) => invoke<void>("set_style", { style });
