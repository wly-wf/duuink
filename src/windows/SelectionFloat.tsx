import "../styles/SelectionFloat.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

function applyFloatThemeFromStorage() {
  try {
    const stored = JSON.parse(
      window.localStorage.getItem("duuink-appearance")
        ?? window.localStorage.getItem("ai-translate-appearance")
        ?? "null",
    ) as { themeMode?: "light" | "dark" | "system" } | null;
    const systemDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
    const mode = stored?.themeMode ?? "system";
    const resolved = mode === "system" ? (systemDark ? "dark" : "light") : mode;
    document.documentElement.dataset.theme = resolved;
    document.documentElement.dataset.themeMode = mode;
    document.documentElement.style.colorScheme = resolved;
  } catch {
    // Keep current theme attribute if storage is unavailable.
  }
}

export function SelectionFloat() {
  const [translating, setTranslating] = useState(false);
  const [appearanceCycle, setAppearanceCycle] = useState(0);

  useEffect(() => {
    applyFloatThemeFromStorage();
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    const onThemeSync = () => applyFloatThemeFromStorage();
    window.addEventListener("storage", onThemeSync);
    media?.addEventListener("change", onThemeSync);

    const showListener = listen<{ generation: number }>("selection-float:show", () => {
      applyFloatThemeFromStorage();
      setTranslating(false);
      // Remount the animated layer for every selection, including when the
      // native window is already visible and only moves to a new anchor.
      setAppearanceCycle((cycle) => cycle + 1);
    });
    const hideListener = listen("selection-float:hide", () => {
      setTranslating(false);
    });

    return () => {
      window.removeEventListener("storage", onThemeSync);
      media?.removeEventListener("change", onThemeSync);
      void showListener.then((remove) => remove());
      void hideListener.then((remove) => remove());
    };
  }, []);

  async function translateSelection() {
    setTranslating(true);
    try {
      await invoke("translate_selection_float");
    } catch {
      setTranslating(false);
    }
  }

  return (
    <button
      key={appearanceCycle}
      className="selection-float-button is-visible"
      type="button"
      aria-label="翻译选中文本"
      disabled={translating}
      onClick={() => void translateSelection()}
    >
      <span className="selection-float-pop" aria-hidden="true">
        <span className="selection-float-pearl">
          <svg className="selection-float-icon" viewBox="0 0 64 64" fill="none">
            <g className="selection-float-wen" strokeWidth="5.0" strokeLinecap="round" strokeLinejoin="round">
              <path d="M22.5 12.0 V17.2" />
              <path d="M10.2 18.0 H34.8" />
              <path d="M29.8 18.0 C27.8 27.2 21.8 34.4 11.4 39.2" />
              <path d="M16.2 23.6 C19.8 29.8 25.2 34.8 32.2 38.0" />
            </g>
            <g className="selection-float-a" strokeWidth="5.0" strokeLinecap="round" strokeLinejoin="round">
              <path d="M34.8 52.2 L43.8 29.4 L52.8 52.2" />
              <path d="M38.0 45.0 H49.6" />
            </g>
          </svg>
        </span>
      </span>
    </button>
  );
}
