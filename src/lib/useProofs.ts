import { create } from "zustand";
import { insertPending, listProofs, markSuccess, type Proof } from "./db";

type ProofsState = {
  proofs: Proof[];
  loaded: boolean;
  load: () => Promise<void>;
  /** Add an applied fix (from the suggestions panel) to history. */
  record: (args: { appName: string; before: string; after: string }) => Promise<void>;
};

export const useProofs = create<ProofsState>((set) => ({
  proofs: [],
  loaded: false,

  async load() {
    set({ proofs: await listProofs(), loaded: true });
  },

  async record({ appName, before, after }) {
    const id = crypto.randomUUID();
    const pending = await insertPending({ id, sourceApp: appName, before });
    const completedTs = await markSuccess(id, after);
    set((s) => ({
      proofs: [{ ...pending, after, status: "success", completedTs }, ...s.proofs],
    }));
  },
}));
