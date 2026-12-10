import { invoke } from "@tauri-apps/api/core";

export type ProviderId = "anthropic" | "openai" | "chatgpt_plan";

export const PROVIDERS: Record<
  ProviderId,
  { label: string; keyUrl: string; keyPrefix: string; blurb: string }
> = {
  anthropic: {
    label: "Claude",
    keyUrl: "https://platform.claude.com/settings/keys",
    keyPrefix: "sk-ant-",
    blurb: "Anthropic API key",
  },
  openai: {
    label: "OpenAI API",
    keyUrl: "https://platform.openai.com/api-keys",
    keyPrefix: "sk-",
    blurb: "OpenAI API key",
  },
  chatgpt_plan: {
    label: "ChatGPT plan",
    keyUrl: "https://chatgpt.com",
    keyPrefix: "",
    blurb: "Sign in, uses plan credits",
  },
};

/** Providers that sign in instead of taking a pasted key. */
export const isSignIn = (p: ProviderId) => p === "chatgpt_plan";

export type AiStatus = {
  configured: boolean;
  provider: ProviderId | null;
  provider_label: string | null;
  model: string | null;
  key_hint: string | null;
};

export type ModelOption = { id: string; label: string };

export type ModelSettings = {
  provider: ProviderId | null;
  selected: string;
  models: ModelOption[];
};

export const getAiStatus = () => invoke<AiStatus>("ai_status");

/** Validates the key with the provider, stores it in Windows Credential Manager, and makes it active. */
export const setApiKey = (provider: ProviderId, key: string) =>
  invoke<AiStatus>("set_api_key", { provider, key });

export const setProvider = (provider: ProviderId) =>
  invoke<AiStatus>("set_provider", { provider });

export const storedProviders = () => invoke<ProviderId[]>("stored_providers");

export const removeApiKey = (provider: ProviderId) =>
  invoke<AiStatus>("remove_api_key", { provider });

/** Opens the browser to sign in with ChatGPT; resolves once signed in. */
export const chatgptLogin = () => invoke<AiStatus>("chatgpt_login");
export const chatgptCancelLogin = () => invoke<void>("chatgpt_cancel_login");

export const getModelSettings = () => invoke<ModelSettings>("get_model_settings");

export const setModel = (model: string) => invoke<void>("set_model", { model });

export function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
