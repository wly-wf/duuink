import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { nativeInvoke } from "./useUserPreferences";
import { ModelRefreshIcon } from "./sharedUI";

export function ShortcutSettings({ shortcut }: { shortcut: string }) {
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
    try { await nativeInvoke("set_user_preference", { preference: "selectionShortcut", value }); }
    catch (error) { setError(String(error)); }
    finally { saving.current = false; setBusy(false); }
  }, []);
  useEffect(() => {
    let cancelled = false;
    const version = statusVersion.current;
    void nativeInvoke<string | null>("get_shortcut_error").then((value) => { if (!cancelled && version === statusVersion.current) setError(value ?? ""); })
      .catch(() => { if (!cancelled && version === statusVersion.current) setError("无法读取快捷键状态，请重试。"); });
    return () => { cancelled = true; };
  }, []);
  useEffect(() => {
    if (!recording) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // Windows consumes the currently registered combination before keydown.
    void listen<string>("selection-shortcut-recorded", (event) => {
      if (!cancelled) void save(event.payload);
    }).then((remove) => { if (cancelled) remove(); else unlisten = remove; }).catch(() => undefined);
    return () => { cancelled = true; unlisten?.(); };
  }, [recording, save]);
  return <div className="settings-page-view">
    <div className="shortcut-setting-row">
      <div><strong>划词翻译</strong></div>
      <div className="shortcut-setting-control">
        <button type="button" className="shortcut-record-button" aria-label="设置划词翻译快捷键" disabled={busy}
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
        <button type="button" className="provider-refresh-button shortcut-reset-button" aria-label="恢复默认" title="恢复默认" disabled={busy || shortcut === "Alt+T"} onClick={() => void save("Alt+T")}><ModelRefreshIcon /></button>
      </div>
    </div>
    {error && <p className="notice" role="alert">{error}</p>}
  </div>;
}
