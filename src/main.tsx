import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Badge } from "./components/Badge";
import { SuggestionPanel } from "./components/SuggestionPanel";
import "./styles/globals.css";

const windowKind = new URLSearchParams(window.location.search).get("window");

const floating: Record<string, React.ReactNode> = {
  badge: <Badge />,
  panel: <SuggestionPanel />,
};

if (windowKind && windowKind in floating) {
  document.documentElement.classList.add("overlay-window");
  document.body.classList.add("overlay-window");
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{(windowKind && floating[windowKind]) || <App />}</React.StrictMode>,
);
