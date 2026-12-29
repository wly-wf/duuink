import { useEffect, useState } from "react";
import {
  FONT_SIZE_LIMITS,
  nativeInvoke,
  type AccentColor,
  type ThemeMode,
  type TranslationDirection,
} from "../../hooks/useUserPreferences";
import type { ModelChoice } from "../../lib/providerCatalog";
import type { ProviderId } from "../../lib/providerTypes";
import { FontSettings } from "../FontSettings";
import { OcrSettings } from "../OcrSettings";
import { AccentColorPicker, FontSizeStepper, InlineSelect, ModelPicker, SegmentedControl } from "../sharedUI";

type PreferencesSettingsPageProps = {
  defaultModelChoices: ModelChoice[];
  quickTranslateProvider: ProviderId | null;
  quickTranslateModel: string | null;
  setQuickTranslateProvider: (value: ProviderId | null) => void;
  setQuickTranslateModel: (value: string | null) => void;
  translationDirection: TranslationDirection;
  setTranslationDirection: (value: TranslationDirection) => void;
  themeMode: ThemeMode;
  setThemeMode: (value: ThemeMode) => void;
  accentColor: AccentColor;
  setAccentColor: (value: AccentColor) => void;
  sourceFont: string | null;
  translationFont: string | null;
  setSourceFont: (value: string | null) => void;
  setTranslationFont: (value: string | null) => void;
  fontError: string;
  sourceFontSize: number;
  translationFontSize: number;
  setSourceFontSize: (value: number) => void;
  setTranslationFontSize: (value: number) => void;
  defaultOcrEngine: "wechat" | "rapidocr";
  setDefaultOcrEngine: (value: "wechat" | "rapidocr") => void;
};

export function PreferencesSettingsPage({
  defaultModelChoices,
  quickTranslateProvider,
  quickTranslateModel,
  setQuickTranslateProvider,
  setQuickTranslateModel,
  translationDirection,
  setTranslationDirection,
  themeMode,
  setThemeMode,
  accentColor,
  setAccentColor,
  sourceFont,
  translationFont,
  setSourceFont,
  setTranslationFont,
  fontError,
  sourceFontSize,
  translationFontSize,
  setSourceFontSize,
  setTranslationFontSize,
  defaultOcrEngine,
  setDefaultOcrEngine,
}: PreferencesSettingsPageProps) {
  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(true);
  const [autostartError, setAutostartError] = useState("");

  useEffect(() => {
    let cancelled = false;
    setAutostartBusy(true);
    setAutostartError("");
    void nativeInvoke<boolean>("get_autostart")
      .then((enabled) => { if (!cancelled) setAutostart(Boolean(enabled)); })
      .catch((error) => { if (!cancelled) setAutostartError(String(error)); })
      .finally(() => { if (!cancelled) setAutostartBusy(false); });
    return () => { cancelled = true; };
  }, []);

  async function updateAutostart(enabled: boolean) {
    setAutostartBusy(true);
    setAutostartError("");
    try {
      setAutostart(await nativeInvoke<boolean>("set_autostart", { enabled }));
    } catch (error) {
      setAutostartError(String(error));
    } finally {
      setAutostartBusy(false);
    }
  }

  const selectedChoice = defaultModelChoices.find((choice) => choice.providerId === quickTranslateProvider && (choice.model === quickTranslateModel || quickTranslateModel === null)) ?? null;

  return <div className="settings-page-view preferences-settings-page">
    <section className="preferences-section" aria-labelledby="preferences-general-title">
      <header className="preferences-section-heading"><h2 id="preferences-general-title">偏好</h2></header>
      <div className="preferences-section-rows">
        <div className="default-quick-model-card">
          <div className="default-quick-model-copy"><strong>默认快速翻译模型</strong></div>
          <div className="default-quick-model-control">
            <ModelPicker
              value={selectedChoice?.id ?? null}
              choices={defaultModelChoices}
              ariaLabel="设置默认快速翻译模型"
              onChange={(choice) => {
                setQuickTranslateProvider(choice.providerId);
                setQuickTranslateModel(choice.model);
              }}
            />
          </div>
        </div>
        <div className="preference-setting-row direction-setting-row">
          <div><strong>新任务默认翻译方向</strong></div>
          <InlineSelect ariaLabel="新任务默认翻译方向" showCheck={false} value={{ auto: "智能中英互译", zh: "始终译成中文", en: "始终译成英文" }[translationDirection]}
            options={["智能中英互译", "始终译成中文", "始终译成英文"]}
            onChange={(value) => setTranslationDirection(value === "始终译成中文" ? "zh" : value === "始终译成英文" ? "en" : "auto")} />
        </div>
        <div className="appearance-setting-row"><div><strong>颜色模式</strong></div><SegmentedControl ariaLabel="颜色模式" value={themeMode} options={[{ value: "light", label: "浅色", icon: "light" }, { value: "dark", label: "深色", icon: "dark" }, { value: "system", label: "跟随系统", icon: "system" }]} onChange={(value) => setThemeMode(value as ThemeMode)} /></div>
        <div className="accent-color-setting-row"><div><strong>主题色</strong></div><AccentColorPicker value={accentColor} onChange={setAccentColor} /></div>
      </div>
    </section>
    <section className="preferences-section" aria-labelledby="preferences-font-title">
      <header className="preferences-section-heading"><h2 id="preferences-font-title">字体</h2></header>
      <FontSettings sourceFont={sourceFont} translationFont={translationFont} setSourceFont={setSourceFont} setTranslationFont={setTranslationFont} fontError={fontError} />
      <div className="preferences-section-rows">
        <div className="font-size-setting-row"><div><strong>原文字号</strong></div><FontSizeStepper ariaLabel="原文字号" value={sourceFontSize} limits={FONT_SIZE_LIMITS} onChange={setSourceFontSize} /></div>
        <div className="font-size-setting-row"><div><strong>译文字号</strong></div><FontSizeStepper ariaLabel="译文字号" value={translationFontSize} limits={FONT_SIZE_LIMITS} onChange={setTranslationFontSize} /></div>
      </div>
    </section>
    <section className="preferences-section" aria-labelledby="preferences-screenshot-title">
      <header className="preferences-section-heading"><h2 id="preferences-screenshot-title">截图翻译</h2></header>
      <div className="preferences-section-rows">
        <div className="preference-setting-row direction-setting-row ocr-default-setting-row"><div><strong>默认 OCR</strong></div><InlineSelect ariaLabel="默认 OCR" showCheck={false} value={defaultOcrEngine === "rapidocr" ? "RapidOCR" : "微信 OCR"} options={["微信 OCR", "RapidOCR"]} onChange={(value) => setDefaultOcrEngine(value === "RapidOCR" ? "rapidocr" : "wechat")} /></div>
        <OcrSettings />
      </div>
    </section>
    <section className="preferences-section" aria-labelledby="preferences-other-title">
      <header className="preferences-section-heading"><h2 id="preferences-other-title">其他</h2></header>
      <div className="preferences-section-rows"><div className="preference-setting-row"><div><strong>启动时自动运行</strong></div><label className="settings-switch"><input autoComplete="off" aria-label="启动时自动运行" type="checkbox" checked={autostart} disabled={autostartBusy} onChange={(event) => void updateAutostart(event.target.checked)} /><span aria-hidden="true" /></label></div></div>
      {autostartError && <p className="notice" role="alert">{autostartError}</p>}
    </section>
  </div>;
}
