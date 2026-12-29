import { invoke } from "@tauri-apps/api/core";

export type SystemFont = { id: string; name: string };
const loadedFonts = new Map<string, Promise<string>>();
export const validFontId = (id: unknown): id is string => typeof id === "string" && /^system-[0-9a-f]{16}$/.test(id);

export function loadSystemFont(id: string): Promise<string> {
  if (!validFontId(id)) return Promise.reject(new Error("字体标识无效。"));
  const existing = loadedFonts.get(id);
  if (existing) return existing;
  const pending = (async () => {
    const family = await invoke<string>("resolve_system_font", { id });
    if (!family || /[\r\n\0]/.test(family)) throw new Error("系统字体名称无效。");
    return JSON.stringify(family);
  })();
  loadedFonts.set(id, pending);
  void pending.catch(() => { if (loadedFonts.get(id) === pending) loadedFonts.delete(id); });
  return pending;
}
