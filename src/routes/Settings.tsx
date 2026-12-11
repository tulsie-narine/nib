import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { X } from "lucide-react";
import { ApiKeyForm } from "../components/ApiKeyForm";
import {
  PROVIDERS,
  errorMessage,
  getAiStatus,
  getModelSettings,
  isSignIn,
  removeApiKey,
  setModel,
  setProvider,
  storedProviders,
  type AiStatus,
  type ModelSettings,
  type ProviderId,
} from "../lib/ai";
import { checkLaunchAtLogin, setLaunchAtLogin } from "../lib/permissions";
import { getCheckerPrefs, setCheckingEnabled, setDictionary } from "../lib/check";
import { MAX_STYLE_NOTES, getStyle, setStyle, type Length, type Style, type Tone } from "../lib/api";

export function Settings({ onReplayIntro }: { onReplayIntro: () => void }) {
  const [checking, setChecking] = useState(true);
  const [autostart, setAutostart] = useState(false);
  const [version, setVersion] = useState("");

  useEffect(() => {
    void getCheckerPrefs().then((p) => setChecking(p.enabled));
    void checkLaunchAtLogin().then(setAutostart);
    void getVersion().then(setVersion);
    const off = listen<boolean>("checking-enabled", (e) => setChecking(e.payload));
    return () => void off.then((f) => f());
  }, []);

  return (
    <div>
      <h1 className="display text-[30px] leading-tight pt-9 pb-6">Settings</h1>

      <Group title="Checking">
        <Row
          label="Check as I type"
          hint="Spelling and grammar in any app, checked on this PC."
          control={
            <Switch
              value={checking}
              onChange={async (v) => {
                await setCheckingEnabled(v);
                setChecking(v);
              }}
            />
          }
        />
        <Row
          label="Start with Windows"
          hint="Nib waits in the system tray."
          control={<Switch value={autostart} onChange={async (v) => setAutostart(await setLaunchAtLogin(v))} />}
        />
      </Group>

      <Group title="AI rewrite" note="optional">
        <AiSettings />
      </Group>

      <Group title="Writing style" note="for AI rewrites">
        <WritingStyle />
      </Group>

      <Group title="Dictionary">
        <Dictionary />
      </Group>

      <footer className="mt-8 px-1 flex items-center gap-3 text-[12px] text-[var(--ink-3)]">
        <span>Nib {version}</span>
        <span>·</span>
        <button onClick={onReplayIntro} className="hover:text-[var(--ink)] cursor-pointer">
          Replay intro
        </button>
      </footer>
    </div>
  );
}

function Group({ title, note, children }: { title: string; note?: string; children: React.ReactNode }) {
  return (
    <section className="mb-6">
      <div className="flex items-baseline gap-2 mb-2.5 px-1">
        <h2 className="text-[13px] font-semibold text-[var(--ink-2)]">{title}</h2>
        {note && <span className="text-[12px] text-[var(--ink-3)]">{note}</span>}
      </div>
      <div className="rounded-2xl bg-[var(--sheet)] border border-[var(--rule)] shadow-[var(--shadow-sm)] px-5 [&>*:last-child]:border-b-0">
        {children}
      </div>
    </section>
  );
}

function Row({ label, hint, control }: { label: React.ReactNode; hint?: React.ReactNode; control?: React.ReactNode }) {
  return (
    <div className="flex items-center gap-6 py-4 border-b border-[var(--rule-2)]">
      <div className="flex-1 min-w-0">
        <div className="text-[14px] font-medium">{label}</div>
        {hint && <div className="text-[12px] text-[var(--ink-2)] mt-0.5 truncate">{hint}</div>}
      </div>
      {control}
    </div>
  );
}

function Switch({ value, onChange }: { value: boolean; onChange: (v: boolean) => void }) {
  return (
    <button
      role="switch"
      aria-checked={value}
      onClick={() => onChange(!value)}
      className={`relative h-[22px] w-[38px] shrink-0 rounded-full transition-colors duration-200 cursor-pointer ${
        value ? "bg-[var(--brand)]" : "bg-[#d5d9e0]"
      }`}
    >
      <span
        className={`absolute top-[3px] h-[16px] w-[16px] rounded-full bg-white shadow-[0_1px_2px_rgb(0_0_0/0.2)] transition-all duration-200 ${
          value ? "left-[19px]" : "left-[3px]"
        }`}
      />
    </button>
  );
}

const linkBtn = "text-[12.5px] font-medium text-[var(--brand)] hover:underline cursor-pointer";

function AiSettings() {
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [models, setModels] = useState<ModelSettings | null>(null);
  const [stored, setStored] = useState<ProviderId[]>([]);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = async () => {
    setError(null);
    const [s, keys] = await Promise.all([getAiStatus(), storedProviders()]);
    setStatus(s);
    setStored(keys);
    setModels(null);
    if (s.configured) getModelSettings().then(setModels).catch((e) => setError(errorMessage(e)));
  };

  useEffect(() => {
    void refresh();
  }, []);

  const run = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await refresh();
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  if (!status) return null;

  const others = stored.filter((p) => p !== status.provider);
  const missing = (Object.keys(PROVIDERS) as ProviderId[]).filter((p) => !stored.includes(p));
  const showForm = !status.configured || adding;

  return (
    <>
      {status.configured && status.provider && (
        <Row
          label={status.provider_label}
          hint={status.key_hint}
          control={
            models ? (
              <select
                value={models.selected}
                onChange={(e) => void run(() => setModel(e.target.value))}
                className="max-w-[220px] text-[13px] pl-2.5 pr-1 py-1.5 rounded-lg border border-[var(--rule)] bg-[var(--sheet)] outline-none focus:border-[var(--brand)] cursor-pointer"
              >
                {models.models.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.label}
                  </option>
                ))}
              </select>
            ) : (
              <span className="text-[12px] text-[var(--ink-3)]">…</span>
            )
          }
        />
      )}

      {status.configured && (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-1 py-3">
          {others.map((p) => (
            <button key={p} onClick={() => void run(() => setProvider(p))} className={linkBtn}>
              Use {PROVIDERS[p].label}
            </button>
          ))}
          {missing.length > 0 && !adding && (
            <button onClick={() => setAdding(true)} className={linkBtn}>
              Add another
            </button>
          )}
          <span className="flex-1" />
          <button
            onClick={() => void run(() => removeApiKey(status.provider!))}
            className="text-[12.5px] text-[var(--ink-3)] hover:text-[var(--pen)] cursor-pointer"
          >
            {status.provider && isSignIn(status.provider) ? "Sign out" : "Remove key"}
          </button>
        </div>
      )}

      {error && <p className="py-2 text-[12px] text-[var(--pen)]">{error}</p>}

      {showForm && (
        <div className="relative py-4">
          {!status.configured && (
            <p className="text-[12.5px] text-[var(--ink-2)] mb-4 max-w-[460px]">
              Connect Claude or ChatGPT to rewrite a whole field in one click. Spelling and grammar checks don't need
              it.
            </p>
          )}
          {adding && (
            <button
              onClick={() => setAdding(false)}
              className="absolute right-0 top-3 p-1 text-[var(--ink-3)] hover:text-[var(--ink)] cursor-pointer"
              aria-label="Cancel"
            >
              <X size={14} />
            </button>
          )}
          <ApiKeyForm
            initialProvider={missing[0] ?? "anthropic"}
            onSaved={() => {
              setAdding(false);
              void refresh();
            }}
          />
        </div>
      )}
    </>
  );
}

function Dictionary() {
  const [words, setWords] = useState<string[]>([]);
  const [input, setInput] = useState("");

  useEffect(() => {
    void getCheckerPrefs().then((p) => setWords(p.dictionary));
  }, []);

  const save = (next: string[]) => {
    setWords(next);
    void setDictionary(next);
  };

  const add = (raw: string) => {
    const word = raw.trim().replace(/,+$/, "").trim();
    if (word && !words.includes(word)) save([...words, word]);
    setInput("");
  };

  return (
    <div className="py-4 flex flex-wrap gap-1.5">
      {words.map((w) => (
        <span
          key={w}
          className="inline-flex items-center gap-1 rounded-full bg-[var(--brand-soft)] text-[var(--brand-2)] pl-2.5 pr-1.5 py-0.5 text-[12.5px] font-medium"
        >
          {w}
          <button
            onClick={() => save(words.filter((x) => x !== w))}
            className="opacity-60 hover:opacity-100 cursor-pointer"
            aria-label={`Remove ${w}`}
          >
            <X size={11} />
          </button>
        </span>
      ))}
      <input
        value={input}
        onChange={(e) => (e.target.value.endsWith(",") ? add(e.target.value) : setInput(e.target.value))}
        onKeyDown={(e) => e.key === "Enter" && add(input)}
        onBlur={() => input && add(input)}
        placeholder={words.length ? "Add…" : "Names, jargon, anything Nib shouldn't flag"}
        className="flex-1 min-w-[160px] bg-transparent text-[13px] py-0.5 outline-none placeholder:text-[var(--ink-3)]"
      />
    </div>
  );
}

const TONES: { id: Tone; label: string; hint: string }[] = [
  { id: "work_chat", label: "Work chat", hint: "Clear, friendly and firm." },
  { id: "formal", label: "Formal", hint: "Polished, for leadership or customers." },
  { id: "casual", label: "Casual", hint: "Relaxed, for teammates you know well." },
];

const LENGTHS: { id: Length; label: string }[] = [
  { id: "shorter", label: "Shorter" },
  { id: "same", label: "Same" },
];

function WritingStyle() {
  const [style, setLocal] = useState<Style | null>(null);
  const [notes, setNotes] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    void getStyle().then((s) => {
      setLocal(s);
      setNotes(s.notes);
    });
  }, []);

  const save = async (next: Style) => {
    setLocal(next);
    await setStyle(next);
    setSaved(true);
    setTimeout(() => setSaved(false), 1200);
  };

  if (!style) return null;
  const tone = TONES.find((t) => t.id === style.tone) ?? TONES[0];

  return (
    <>
      <Row
        label="Tone"
        hint={tone.hint}
        control={<Segmented options={TONES} value={style.tone} onChange={(t) => void save({ ...style, tone: t })} />}
      />
      <Row
        label="Length"
        hint={style.length === "shorter" ? "Cut filler and repetition." : "Keep it about as long as you wrote it."}
        control={<Segmented options={LENGTHS} value={style.length} onChange={(l) => void save({ ...style, length: l })} />}
      />
      <div className="py-4 border-b border-[var(--rule-2)]">
        <div className="flex items-baseline gap-2">
          <div className="text-[14px] font-medium">Your style</div>
          <span className="text-[12px] text-[var(--ink-3)]">optional</span>
          <span className="flex-1" />
          <span className={`text-[11.5px] text-[var(--ok)] transition-opacity ${saved ? "opacity-100" : "opacity-0"}`}>
            Saved
          </span>
        </div>
        <textarea
          value={notes}
          maxLength={MAX_STYLE_NOTES}
          rows={2}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={() => notes !== style.notes && void save({ ...style, notes })}
          placeholder="e.g. Canadian spelling. No exclamation marks. I sign off with “Thanks”."
          className="mt-2 w-full resize-none rounded-[10px] border border-[var(--rule)] bg-[var(--sheet)] px-3 py-2 text-[13px] leading-snug outline-none focus:border-[var(--brand)] placeholder:text-[var(--ink-3)]"
        />
      </div>
    </>
  );
}

function Segmented<T extends string>({
  options,
  value,
  onChange,
}: {
  options: { id: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  return (
    <div className="inline-flex shrink-0 p-[3px] rounded-[10px] bg-[var(--paper)] border border-[var(--rule)]">
      {options.map((o) => (
        <button
          key={o.id}
          onClick={() => o.id !== value && onChange(o.id)}
          className={`px-3 py-1 rounded-[7px] text-[12.5px] cursor-pointer transition-all ${
            value === o.id
              ? "bg-[var(--sheet)] text-[var(--ink)] font-medium shadow-[0_1px_2px_rgb(0_0_0/0.08),0_0_0_1px_var(--rule)]"
              : "text-[var(--ink-2)] hover:text-[var(--ink)]"
          }`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
