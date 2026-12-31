import "../styles/SelectionFloat.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { BrandGlyph } from "../components/BrandGlyph";

type FloatPhase = "hidden" | "preparing" | "visible" | "exiting";

interface ShowPayload {
  generation?: number;
  seq?: number;
}

interface HidePayload {
  seq?: number;
  immediate?: boolean;
}

interface VisibilitySnapshot {
  visible: boolean;
  seq: number;
}

const EXIT_DURATION_MS = 120;

function prefersReducedMotion() {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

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
    // Never set color-scheme on the transparent selection-float WebView2 host:
    // Chromium paints an opaque Canvas background under color-scheme during
    // opacity fade-out, leaving a white square before SW_HIDE.
    document.documentElement.style.removeProperty("color-scheme");
  } catch {
    // Keep current theme attribute if storage is unavailable.
  }
}

export function SelectionFloat() {
  const [translating, setTranslating] = useState(false);
  const [phase, setPhase] = useState<FloatPhase>("hidden");
  const phaseRef = useRef<FloatPhase>("hidden");
  const latestSeqRef = useRef<number>(0);
  const rafRef = useRef<number | null>(null);
  const hideTimerRef = useRef<number | null>(null);

  function updatePhase(next: FloatPhase) {
    phaseRef.current = next;
    setPhase(next);
  }

  function clearScheduledMotion() {
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
  }

  function beginEntrance() {
    clearScheduledMotion();
    applyFloatThemeFromStorage();
    setTranslating(false);

    if (prefersReducedMotion()) {
      updatePhase("visible");
      return;
    }

    // Snap cleanly to the transparent starting pose without unmounting the
    // DOM node (preserving the GPU compositor layer), then trigger the
    // entrance animation on the next animation frame.
    updatePhase("preparing");
    rafRef.current = window.requestAnimationFrame(() => {
      rafRef.current = null;
      updatePhase("visible");
    });
  }

  useEffect(() => {
    let disposed = false;
    applyFloatThemeFromStorage();
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    const onThemeSync = () => applyFloatThemeFromStorage();
    window.addEventListener("storage", onThemeSync);
    media?.addEventListener("change", onThemeSync);

    const showListener = listen<ShowPayload>("selection-float:show", (event) => {
      const seq = event.payload?.seq;
      if (typeof seq === "number") {
        if (seq < latestSeqRef.current) return;
        latestSeqRef.current = seq;
      }
      beginEntrance();
    });

    const hideListener = listen<HidePayload | null | undefined>("selection-float:hide", (event) => {
      const payload = event.payload ?? undefined;
      const seq = typeof payload?.seq === "number" ? payload.seq : undefined;
      if (seq !== undefined) {
        if (seq < latestSeqRef.current) return;
        latestSeqRef.current = seq;
      }

      clearScheduledMotion();
      setTranslating(false);

      const acknowledgeNativeHide = () => {
        if (seq !== undefined) {
          void invoke("finish_selection_float_hide", { seq }).catch(() => undefined);
        }
      };

      if (payload?.immediate || prefersReducedMotion() || phaseRef.current === "hidden") {
        updatePhase("hidden");
        if (!payload?.immediate) {
          acknowledgeNativeHide();
        }
        return;
      }

      updatePhase("exiting");
      hideTimerRef.current = window.setTimeout(() => {
        hideTimerRef.current = null;
        updatePhase("hidden");
        // Commit one fully-transparent frame before SW_HIDE so the GPU
        // swapchain never holds a stale visible frame on the next reveal.
        rafRef.current = window.requestAnimationFrame(() => {
          rafRef.current = null;
          acknowledgeNativeHide();
        });
      }, EXIT_DURATION_MS);
    });

    // If a selection occurred while this WebView was still mounting and
    // registering listeners, reconcile immediately with the native visibility
    // state so the first selection never stays invisible.
    if ("__TAURI_INTERNALS__" in window) {
      void Promise.all([showListener, hideListener]).then(() => {
        if (disposed) return;
        return invoke<VisibilitySnapshot>("selection_float_ready")
          .then((snapshot) => {
            if (disposed || !snapshot) return;
            if (snapshot.seq < latestSeqRef.current) return;
            latestSeqRef.current = snapshot.seq;
            if (snapshot.visible && phaseRef.current === "hidden") {
              beginEntrance();
            }
          })
          .catch(() => undefined);
      });
    }

    return () => {
      disposed = true;
      clearScheduledMotion();
      window.removeEventListener("storage", onThemeSync);
      media?.removeEventListener("change", onThemeSync);
      void showListener.then((remove) => remove());
      void hideListener.then((remove) => remove());
    };
  }, []);

  async function translateSelection() {
    if (translating || phaseRef.current === "exiting") return;
    setTranslating(true);
    try {
      await invoke("translate_selection_float");
    } catch {
      setTranslating(false);
    }
  }

  return (
    <button
      className={`selection-float-button is-${phase}`}
      type="button"
      aria-label="翻译选中文本"
      disabled={translating}
      onClick={() => void translateSelection()}
    >
      <span className="selection-float-pop" aria-hidden="true">
        <span className="selection-float-seal">
          <BrandGlyph
            className="selection-float-icon"
            groupClassName="selection-float-glyph"
            strokeWidth={5.6}
          />
          <span className="selection-float-ember" />
        </span>
      </span>
    </button>
  );
}
