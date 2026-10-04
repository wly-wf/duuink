import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Icon, useDialogLifecycle } from "./sharedUI";
import { type SystemFont } from "./systemFonts";
import { isTauriDesktop, nativeInvoke } from "./useUserPreferences";

type Props = {
  sourceFont: string | null; translationFont: string | null;
  setSourceFont: (value: string | null) => void; setTranslationFont: (value: string | null) => void;
  fontError: string;
};

function FontSample({ font }: { font: { id: string | null; name: string } }) {
  const family = font.id ? JSON.stringify(font.name) : undefined;
  return <span className="font-picker-icon" aria-hidden="true" style={{ fontFamily: family, fontWeight: 400 }}>Aa</span>;
}

export function FontSettings({ sourceFont, translationFont, setSourceFont, setTranslationFont, fontError }: Props) {
  const [systemFonts, setSystemFonts] = useState<SystemFont[]>([]);
  const [search, setSearch] = useState("");
  const [systemError, setSystemError] = useState("");
  const scanVersion = useRef(0);
  const [picker, setPicker] = useState<"source" | "translation" | null>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLDivElement>(null);
  useDialogLifecycle(picker !== null, () => setPicker(null), closeButton, trigger);
  useEffect(() => {
    if (!isTauriDesktop() || (!picker && systemFonts.length > 0)) return;
    const version = ++scanVersion.current;
    let cancelled = false;
    setSystemError("");
    void nativeInvoke<SystemFont[]>("get_system_fonts")
      .then((values) => { if (!cancelled && version === scanVersion.current) setSystemFonts(values ?? []); })
      .catch(() => { if (!cancelled) setSystemError("系统字体读取失败，仍可选择默认字体。"); });
    return () => { cancelled = true; };
  }, [picker]);

  function selector(kind: "source" | "translation", label: string, value: string | null) {
    const name = value ? systemFonts.find((font) => font.id === value)?.name ?? "已选字体（未找到）" : "默认字体";
    return <div className="font-size-setting-row font-family-setting-row"><div><strong>{label}</strong></div>
      <div className="default-quick-model-control"><div className="model-picker">
        <button type="button" className="model-picker-trigger font-picker-trigger" aria-label={`选择${label}`} aria-haspopup="dialog" aria-expanded={picker === kind}
          onClick={(event) => { trigger.current = event.currentTarget; setSearch(""); setPicker(kind); }}>
          <FontSample font={{ id: value, name }} /><span className="model-picker-value"><strong>{name}</strong></span>
        </button>
      </div>
        <p className={`font-family-preview font-family-preview-${kind}`}>
          你好，世界。Hello, world! 123
        </p>
      </div>
    </div>;
  }
  const selected = picker === "source" ? sourceFont : translationFont;
  const choose = (value: string | null) => {
    if (picker === "source") setSourceFont(value); else setTranslationFont(value);
    setPicker(null);
  };
  return <div className="custom-font-settings preferences-section-rows">
    {selector("source", "原文字体", sourceFont)}
    {selector("translation", "译文字体", translationFont)}
    {fontError && <p className="notice" role="alert">{fontError}</p>}
    {picker && createPortal(<>
      <button type="button" className="model-dialog-backdrop" aria-label="关闭字体选择页面" onClick={() => setPicker(null)} />
      <div ref={dialog} className="model-dialog-card font-picker-page" role="dialog" aria-modal="true" aria-label={picker === "source" ? "选择原文字体" : "选择译文字体"}
        onKeyDown={(event) => {
          if (event.key !== "Tab") return;
          const focusable = dialog.current?.querySelectorAll<HTMLElement>("button:not(:disabled), input:not([hidden]):not(:disabled)");
          if (!focusable?.length) return;
          const first = focusable[0]; const last = focusable[focusable.length - 1];
          if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
          else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
        }}>
        <header className="model-dialog-header"><div className="model-dialog-heading"><h2>{picker === "source" ? "原文字体" : "译文字体"}</h2></div>
          <button ref={closeButton} type="button" className="model-dialog-close" aria-label="返回字体设置" onClick={() => setPicker(null)}><Icon name="close" /></button>
        </header>
        <div className="font-picker-search"><input autoComplete="off" type="search" aria-label="搜索字体" placeholder="搜索字体名称…" value={search} onChange={(event) => setSearch(event.target.value)} /></div>
        <div className="model-dialog-list font-picker-list" role="list" aria-label="可用字体">
          {[{ id: null, name: "默认字体" }, ...systemFonts].filter((font) => !font.id || font.name.toLowerCase().includes(search.trim().toLowerCase())).map((font) => <div role="listitem" key={font.id ?? "default"}>
            <button type="button" className={`font-picker-option${selected === font.id ? " is-selected" : ""}`} aria-label={`使用${font.name}`} aria-pressed={selected === font.id} onClick={() => choose(font.id)}>
              <FontSample font={font} /><span className="font-picker-option-copy"><strong>{font.name}</strong></span>
            </button>
          </div>)}
          {systemError && <p className="notice" role="alert">{systemError}</p>}
          {search.trim() && !systemFonts.some((font) => font.name.toLowerCase().includes(search.trim().toLowerCase())) && <p className="font-settings-hint">没有找到匹配的字体。</p>}
        </div>
      </div>
    </>, document.body)}
  </div>;
}
