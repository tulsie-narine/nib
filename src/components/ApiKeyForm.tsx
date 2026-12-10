import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowRight, ArrowUpRight, Loader2 } from "lucide-react";
import {
  PROVIDERS,
  chatgptCancelLogin,
  chatgptLogin,
  errorMessage,
  isSignIn,
  setApiKey,
  type AiStatus,
  type ProviderId,
} from "../lib/ai";

const OPTIONS: { id: ProviderId; label: string }[] = [
  { id: "anthropic", label: "Claude" },
  { id: "chatgpt_plan", label: "ChatGPT plan" },
  { id: "openai", label: "OpenAI key" },
];

/** Pick a provider, then paste a key or sign in. */
export function ApiKeyForm({
  initialProvider = "anthropic",
  onSaved,
}: {
  initialProvider?: ProviderId;
  onSaved: (status: AiStatus) => void;
}) {
  const [provider, setProvider] = useState<ProviderId>(initialProvider);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const meta = PROVIDERS[provider];

  const attempt = async (fn: () => Promise<AiStatus>) => {
    setBusy(true);
    setError(null);
    try {
      const status = await fn();
      setKey("");
      onSaved(status);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-3 w-full text-left">
      <div className="inline-flex self-start p-[3px] rounded-[10px] bg-[var(--paper)] border border-[var(--rule)]">
        {OPTIONS.map((o) => (
          <button
            key={o.id}
            type="button"
            disabled={busy}
            onClick={() => {
              setProvider(o.id);
              setError(null);
            }}
            className={`px-3.5 py-1.5 rounded-[7px] text-[12.5px] transition-all cursor-pointer ${
              provider === o.id
                ? "bg-[var(--sheet)] text-[var(--ink)] shadow-[0_1px_2px_rgb(0_0_0/0.08),0_0_0_1px_var(--rule)]"
                : "text-[var(--ink-2)] hover:text-[var(--ink)]"
            }`}
          >
            {o.label}
          </button>
        ))}
      </div>

      {isSignIn(provider) ? (
        <>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void attempt(chatgptLogin)}
              className="inline-flex items-center gap-2 h-10 px-4 rounded-[10px] btn-brand text-[13px] font-medium hover:opacity-90 cursor-pointer disabled:opacity-60"
            >
              {busy ? <Loader2 size={14} className="animate-spin" /> : null}
              {busy ? "Finish signing in in your browser…" : "Sign in with ChatGPT"}
              {!busy && <ArrowUpRight size={14} />}
            </button>
            {busy && (
              <button
                type="button"
                onClick={() => void chatgptCancelLogin()}
                className="h-10 px-3 text-[12.5px] text-[var(--ink-2)] hover:text-[var(--ink)] cursor-pointer"
              >
                Cancel
              </button>
            )}
          </div>
          <p className="text-[11.5px] text-[var(--ink-3)] leading-relaxed max-w-[480px]">
            Uses your ChatGPT plan's credits. This borrows the sign-in from OpenAI's Codex tool and isn't an official
            integration, so it could stop working.
          </p>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void attempt(() => setApiKey(provider, key));
          }}
          className="flex flex-col gap-2"
        >
          <div className="flex items-center h-10 rounded-[10px] border border-[var(--rule)] bg-[var(--sheet)] focus-within:border-[var(--brand)] transition-colors">
            <input
              type="password"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder={`Paste your ${meta.blurb} (${meta.keyPrefix}…)`}
              autoComplete="off"
              spellCheck={false}
              className="flex-1 min-w-0 bg-transparent pl-3.5 font-mono text-[12.5px] outline-none placeholder:font-sans placeholder:text-[var(--ink-3)]"
            />
            <button
              type="submit"
              disabled={busy || !key.trim()}
              aria-label="Save key"
              className="m-1 h-8 w-8 grid place-items-center rounded-[7px] btn-brand cursor-pointer disabled:opacity-25 disabled:cursor-default transition-opacity"
            >
              {busy ? <Loader2 size={14} className="animate-spin" /> : <ArrowRight size={14} />}
            </button>
          </div>
          <div className="flex items-center gap-3 text-[11.5px] text-[var(--ink-3)]">
            <span>Stored in Windows Credential Manager.</span>
            <button
              type="button"
              onClick={() => void openUrl(meta.keyUrl)}
              className="inline-flex items-center gap-0.5 hover:text-[var(--ink)] cursor-pointer"
            >
              Get a key <ArrowUpRight size={11} />
            </button>
          </div>
        </form>
      )}

      {error && <p className="text-[12px] text-[var(--pen)]">{error}</p>}
    </div>
  );
}
