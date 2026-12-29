import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { nativeInvoke } from "../hooks/useUserPreferences";
import { ModelRefreshIcon } from "./sharedUI";

export function ShortcutSettings({ shortcut, screenshotShortcut = "Alt+O", quickTranslateShortcut = "Alt+Q" }: { shortcut: string; screenshotShortcut?: string; quickTranslateShortcut?: string }) {
  return <div className="settings-page-view">
    <ShortcutSetting label="快速翻译" preference="quickTranslateShortcut" shortcut={quickTranslateShortcut} defaultShortcut="Alt+Q" />
    <ShortcutSetting label="划词翻译" preference="selectionShortcut" shortcut={shortcut} defaultShortcut="Alt+T" />
    <ShortcutSetting label="截图翻译" preference="screenshotShortcut" shortcut={screenshotShortcut} defaultShortcut="Alt+O" />
  </div>;
}

function ShortcutSetting({ label, preference, shortcut, defaultShortcut }: {
  label: string; preference: "selectionShortcut" | "screenshotShortcut" | "quickTranslateShortcut"; shortcut: string; defaultShortcut: string;
}) {
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const saving = useRef(false);
  const statusVersion = useRef(0);
  const save = useCallback(async (value: string) => {
    if (saving.current) return;
    saving.current = true;
    statusVersion.current += 1;
    setRecording(false); setBusy(true); setError("");
    try { await nativeInvoke("set_user_preference", { preference, value }); }
    catch (error) { setError(String(error)); }
    finally { saving.current = false; setBusy(false); }
  }, [preference]);
  useEffect(() => {
    let cancelled = false;
    const version = statusVersion.current;
    const status = preference === "selectionShortcut" ? nativeInvoke<string | null>("get_shortcut_error")
      : nativeInvoke<string | null>("get_shortcut_error", { action: preference === "screenshotShortcut" ? "screenshot" : "quicktranslate" });
    void status.then((value) => { if (!cancelled && version === statusVersion.current) setError(value ?? ""); })
      .catch(() => { if (!cancelled && version === statusVersion.current) setError("无法读取快捷键状态，请重试。"); });
    return () => { cancelled = true; };
  }, [preference]);
  useEffect(() => {
    if (!recording) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // Windows consumes the currently registered combination before keydown.
    const cancelRecording = () => setRecording(false);
    window.addEventListener("blur", cancelRecording);
    void listen<string>("shortcut-recorded", (event) => {
      if (!cancelled) void save(event.payload);
    }).then((remove) => {
      if (cancelled) remove();
      else {
        unlisten = remove;
        void nativeInvoke("set_shortcut_recording", { recording: true }).catch((error) => { if (!cancelled) { setRecording(false); setError(String(error)); } });
      }
    }).catch((error) => { if (!cancelled) { setRecording(false); setError(String(error)); } });
    return () => {
      cancelled = true; unlisten?.();
      window.removeEventListener("blur", cancelRecording);
      void nativeInvoke("set_shortcut_recording", { recording: false }).catch(() => undefined);
    };
  }, [recording, save]);
  return <div>
    <div className="shortcut-setting-row">
      <div><strong>{label}</strong></div>
      <div className="shortcut-setting-control">
        <button type="button" className="shortcut-record-button" aria-label={`设置${label}快捷键`} disabled={busy}
          onClick={() => { statusVersion.current += 1; setRecording(true); setError(""); }} onBlur={() => setRecording(false)}
          onKeyDown={(event) => {
            if (!recording) return;
            if (event.key === "Tab") { setRecording(false); return; }
            event.preventDefault(); event.stopPropagation();
            if (event.key === "Escape") { setRecording(false); return; }
            if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;
            const key = event.key.toUpperCase();
            if (event.metaKey || (!event.ctrlKey && !event.altKey) || !/^(?:[A-Z0-9]|F(?:[1-9]|1[0-9]|2[0-4]))$/.test(key) || key === "F12") {
              setError("请使用 Ctrl 或 Alt 加字母、数字或功能键（F12 除外）。"); return;
            }
            void save([event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+"));
          }}>{recording ? <span className="shortcut-input-caret" aria-hidden="true" /> : shortcut}</button>
        <button type="button" className="provider-refresh-button shortcut-reset-button" aria-label={preference === "selectionShortcut" ? "恢复默认" : `恢复${label}默认快捷键`} title="恢复默认" disabled={busy || shortcut === defaultShortcut} onClick={() => void save(defaultShortcut)}><ModelRefreshIcon /></button>
      </div>
    </div>
    {error && <p className="notice" role="alert">{error}</p>}
  </div>;
}
