import { create } from "zustand";

export type View = "activity" | "settings";

type UIState = {
  view: View;
  setView: (v: View) => void;
};

export const useUI = create<UIState>((set) => ({
  view: "activity",
  setView: (view) => set({ view }),
}));
