import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { api } from "./lib/api";
import "./index.css";

// Errors outside rendering (events, promises) only reach the log.
window.addEventListener("error", (e) => void api.logUiError(e.error instanceof Error ? (e.error.stack ?? e.message) : e.message).catch(() => {}));
window.addEventListener("unhandledrejection", (e) => {
  const r: unknown = e.reason;
  void api.logUiError(r instanceof Error ? (r.stack ?? r.message) : String(r)).catch(() => {});
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>,
);
