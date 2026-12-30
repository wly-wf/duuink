import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { nativeInvoke } from "../hooks/useUserPreferences";
import { ModelRefreshIcon } from "./sharedUI";
import { cn } from "@/lib/utils";
import { Card } from "@/components/ui/card";

export function ShortcutSettings({
  shortcut,
  screenshotShortcut = "Alt+O",
  quickTranslateShortcut = "Alt+Q",
}: {
  shortcut: string;
  screenshotShortcut?: string;
  quickTranslateShortcut?: string;
}) {
  return (
    <div className="settings-page-view w-full">
      <Card className="divide-y divide-border">
        <ShortcutSetting label="快速翻译" preference="quickTranslateShortcut" shortcut={quickTranslateShortcut} defaultShortcut="Alt+Q" />
        <ShortcutSetting label="划词翻译" preference="selectionShortcut" shortcut={shortcut} defaultShortcut="Alt+T" />
        <ShortcutSetting label="截图翻译" preference="screenshotShortcut" shortcut={screenshotShortcut} defaultShortcut="Alt+O" />
      </Card>
    </div>
  );
}

function ShortcutKeycaps({ shortcut }: { shortcut: string }) {
  const parts = shortcut.split("+").filter(Boolean);
  return (
    <span className="inline-flex items-center gap-1">
      {parts.map((part, index) => (
        <span key={`${part}-${index}`} className="inline-flex items-center gap-1">
          {index > 0 && <span className="text-[11px] text-muted-foreground/70">+</span>}
          <kbd className="inline-flex h-6 min-w-6 items-center justify-center rounded-[6px] border border-border-strong bg-surface-subtle px-1.5 font-mono text-[11.5px] font-medium text-foreground shadow-[0_1px_0_rgba(0,0,0,0.08)] dark:shadow-[0_1px_0_rgba(0,0,0,0.45)]">
            {part}
          </kbd>
        </span>
      ))}
    </span>
  );
}

function ShortcutSetting({
  label,
  preference,
  shortcut,
  defaultShortcut,
}: {
  label: string;
  preference: "selectionShortcut" | "screenshotShortcut" | "quickTranslateShortcut";
  shortcut: string;
  defaultShortcut: string;
}) {
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const saving = useRef(false);
  const statusVersion = useRef(0);

  const save = useCallback(
    async (value: string) => {
      if (saving.current) return;
      saving.current = true;
      statusVersion.current += 1;
      setRecording(false);
      setBusy(true);
      setError("");
      try {
        await nativeInvoke("set_user_preference", { preference, value });
      } catch (error) {
        setError(String(error));
      } finally {
        saving.current = false;
        setBusy(false);
      }
    },
    [preference],
  );

  useEffect(() => {
    let cancelled = false;
    const version = statusVersion.current;
    const status =
      preference === "selectionShortcut"
        ? nativeInvoke<string | null>("get_shortcut_error")
        : nativeInvoke<string | null>("get_shortcut_error", {
            action: preference === "screenshotShortcut" ? "screenshot" : "quicktranslate",
          });
    void status
      .then((value) => {
        if (!cancelled && version === statusVersion.current) setError(value ?? "");
      })
      .catch(() => {
        if (!cancelled && version === statusVersion.current) setError("无法读取快捷键状态，请重试。");
      });
    return () => {
      cancelled = true;
    };
  }, [preference]);

  useEffect(() => {
    if (!recording) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const cancelRecording = () => setRecording(false);
    window.addEventListener("blur", cancelRecording);
    void listen<string>("shortcut-recorded", (event) => {
      if (!cancelled) void save(event.payload);
    })
      .then((remove) => {
        if (cancelled) remove();
        else {
          unlisten = remove;
          void nativeInvoke("set_shortcut_recording", { recording: true }).catch((error) => {
            if (!cancelled) {
              setRecording(false);
              setError(String(error));
            }
          });
        }
      })
      .catch((error) => {
        if (!cancelled) {
          setRecording(false);
          setError(String(error));
        }
      });
    return () => {
      cancelled = true;
      unlisten?.();
      window.removeEventListener("blur", cancelRecording);
      void nativeInvoke("set_shortcut_recording", { recording: false }).catch(() => undefined);
    };
  }, [recording, save]);

  return (
    <div>
      <div className="shortcut-setting-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
        <div className="min-w-0">
          <strong className="text-[13px] font-medium text-foreground">{label}</strong>
        </div>
        <div className="shortcut-setting-control flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            className={cn(
              "shortcut-record-button inline-flex h-8 min-w-[72px] items-center justify-center rounded-lg px-2 transition-all duration-150 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/20 disabled:cursor-not-allowed disabled:opacity-45",
              recording
                ? "border border-foreground/40 bg-accent ring-[3px] ring-ring/15"
                : "border border-transparent hover:bg-accent",
            )}
            aria-label={`设置${label}快捷键`}
            disabled={busy}
            onClick={() => {
              statusVersion.current += 1;
              setRecording(true);
              setError("");
            }}
            onBlur={() => setRecording(false)}
            onKeyDown={(event) => {
              if (!recording) return;
              if (event.key === "Tab") {
                setRecording(false);
                return;
              }
              event.preventDefault();
              event.stopPropagation();
              if (event.key === "Escape") {
                setRecording(false);
                return;
              }
              if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;
              const key = event.key.toUpperCase();
              if (
                event.metaKey ||
                (!event.ctrlKey && !event.altKey) ||
                !/^(?:[A-Z0-9]|F(?:[1-9]|1[0-9]|2[0-4]))$/.test(key) ||
                key === "F12"
              ) {
                setError("请使用 Ctrl 或 Alt 加字母、数字或功能键（F12 除外）。");
                return;
              }
              void save(
                [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key]
                  .filter(Boolean)
                  .join("+"),
              );
            }}
          >
            {recording ? <span className="shortcut-input-caret" aria-hidden="true" /> : <ShortcutKeycaps shortcut={shortcut} />}
          </button>
          <button
            type="button"
            className="provider-refresh-button shortcut-reset-button inline-grid size-7 place-items-center rounded-[7px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
            aria-label={preference === "selectionShortcut" ? "恢复默认" : `恢复${label}默认快捷键`}
            title="恢复默认"
            disabled={busy || shortcut === defaultShortcut}
            onClick={() => void save(defaultShortcut)}
          >
            <ModelRefreshIcon />
          </button>
        </div>
      </div>
      {error && (
        <p className="notice border-t border-destructive/20 bg-destructive/8 px-3.5 py-2 text-xs text-destructive" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
