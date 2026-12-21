import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { FloatingPillApp } from "./components/FloatingPillApp";
import "./index.css";

const IS_FLOATING_PILL_WINDOW =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).get("window") === "pill";

// Production WebView2 Lockdown: disable context-menu Inspect and DevTools hotkeys.
if ((import.meta as { env?: { PROD?: boolean } }).env?.PROD) {
  window.addEventListener("contextmenu", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target || !["INPUT", "TEXTAREA"].includes(target.tagName)) {
      e.preventDefault();
    }
  });
  window.addEventListener("keydown", (e) => {
    const key = e.key.toUpperCase();
    if (
      key === "F12" ||
      (e.ctrlKey && e.shiftKey && ["I", "J", "C"].includes(key)) ||
      (e.ctrlKey && key === "U")
    ) {
      e.preventDefault();
      e.stopPropagation();
    }
  });
}

class AppErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { error: Error | null }
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  render() {
    if (this.state.error) {
      return (
        <div className="flex h-screen w-screen flex-col items-center justify-center bg-[#0a0b0d] p-8 text-[#f3f4f6]">
          <div className="max-w-lg rounded-xl border border-[#ff5a1f]/50 bg-[#111317] p-6 font-mono text-xs space-y-3">
            <h1 className="text-sm font-bold text-[#ff5a1f]">
              DriveShift UI Runtime Recovery
            </h1>
            <p className="text-[#929aa6] break-all">
              {this.state.error.message}
            </p>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="rounded bg-[#ff5a1f] px-3 py-1.5 font-semibold text-white"
            >
              Reload Interface
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {IS_FLOATING_PILL_WINDOW ? (
      <FloatingPillApp />
    ) : (
      <AppErrorBoundary>
        <App />
      </AppErrorBoundary>
    )}
  </React.StrictMode>
);
