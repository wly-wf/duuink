import { useEffect, useState } from "react";
import {
  FONT_SIZE_LIMITS,
  nativeInvoke,
  type ThemeMode,
  type TranslationDirection,
} from "../../hooks/useUserPreferences";
import type { ModelChoice } from "../../lib/providerCatalog";
import type { ProviderId } from "../../lib/providerTypes";
import { OcrSettings } from "../OcrSettings";
import { FontSizeStepper, InlineSelect, ModelPicker, SegmentedControl } from "../sharedUI";
import { Card } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";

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

  const selectedChoice =
    defaultModelChoices.find(
      (choice) =>
        choice.providerId === quickTranslateProvider &&
        (choice.model === quickTranslateModel || quickTranslateModel === null),
    ) ?? null;

  return (
    <div className="settings-page-view preferences-settings-page mx-auto w-full max-w-[960px] space-y-7">
      <section className="preferences-section space-y-2.5" aria-labelledby="preferences-general-title">
        <header className="preferences-section-heading px-1">
          <h2 id="preferences-general-title" className="text-xs font-medium tracking-[0.01em] text-muted-foreground">
            偏好
          </h2>
        </header>
        <Card className="preferences-section-rows divide-y divide-border overflow-hidden">
          <div className="default-quick-model-card flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
            <div className="default-quick-model-copy min-w-0 flex-1">
              <strong className="text-[13px] font-medium text-foreground">默认快速翻译模型</strong>
            </div>
            <div className="default-quick-model-control w-full max-w-full @sm:w-auto @sm:max-w-[min(360px,55%)]">
              <ModelPicker
                align="right"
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
          <div className="preference-setting-row direction-setting-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
            <div className="min-w-0">
              <strong className="text-[13px] font-medium text-foreground">新任务默认翻译方向</strong>
            </div>
            <InlineSelect
              ariaLabel="新任务默认翻译方向"
              showCheck={false}
              className="w-full shrink-0 @sm:w-[clamp(156px,26%,220px)]"
              value={{ auto: "智能中英互译", zh: "始终译成中文", en: "始终译成英文" }[translationDirection]}
              options={["智能中英互译", "始终译成中文", "始终译成英文"]}
              onChange={(value) =>
                setTranslationDirection(value === "始终译成中文" ? "zh" : value === "始终译成英文" ? "en" : "auto")
              }
            />
          </div>
          <div className="appearance-setting-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
            <div className="min-w-0">
              <strong className="text-[13px] font-medium text-foreground">颜色模式</strong>
            </div>
            <SegmentedControl
              ariaLabel="颜色模式"
              value={themeMode}
              options={[
                { value: "light", label: "浅色", icon: "light" },
                { value: "dark", label: "深色", icon: "dark" },
                { value: "system", label: "跟随系统", icon: "system" },
              ]}
              onChange={(value) => setThemeMode(value as ThemeMode)}
            />
          </div>
        </Card>
      </section>

      <section className="preferences-section space-y-2.5" aria-labelledby="preferences-font-title">
        <header className="preferences-section-heading px-1">
          <h2 id="preferences-font-title" className="text-xs font-medium tracking-[0.01em] text-muted-foreground">
            字号
          </h2>
        </header>
        <Card className="preferences-section-rows divide-y divide-border overflow-hidden">
          <div className="font-size-setting-row flex h-[78px] min-w-0 items-center justify-between gap-4 px-4">
            <div className="grid min-w-0 flex-1 gap-0.5">
              <strong className="text-[13px] font-medium leading-5 text-foreground">原文字号</strong>
              <p
                className="font-size-preview font-size-preview-source h-8 truncate leading-8 text-muted-foreground"
                style={{ fontSize: `${sourceFontSize}px` }}
              >
                你好，世界。Hello, world! 123
              </p>
            </div>
            <FontSizeStepper
              ariaLabel="原文字号"
              value={sourceFontSize}
              limits={FONT_SIZE_LIMITS}
              onChange={setSourceFontSize}
            />
          </div>
          <div className="font-size-setting-row flex h-[78px] min-w-0 items-center justify-between gap-4 px-4">
            <div className="grid min-w-0 flex-1 gap-0.5">
              <strong className="text-[13px] font-medium leading-5 text-foreground">译文字号</strong>
              <p
                className="font-size-preview font-size-preview-translation h-8 truncate leading-8 text-muted-foreground"
                style={{ fontSize: `${translationFontSize}px` }}
              >
                你好，世界。Hello, world! 123
              </p>
            </div>
            <FontSizeStepper
              ariaLabel="译文字号"
              value={translationFontSize}
              limits={FONT_SIZE_LIMITS}
              onChange={setTranslationFontSize}
            />
          </div>
        </Card>
      </section>

      <section className="preferences-section space-y-2.5" aria-labelledby="preferences-screenshot-title">
        <header className="preferences-section-heading px-1">
          <h2 id="preferences-screenshot-title" className="text-xs font-medium tracking-[0.01em] text-muted-foreground">
            截图翻译
          </h2>
        </header>
        <Card className="preferences-section-rows divide-y divide-border overflow-hidden">
          <div className="preference-setting-row direction-setting-row ocr-default-setting-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
            <div className="min-w-0">
              <strong className="text-[13px] font-medium text-foreground">默认 OCR</strong>
            </div>
            <InlineSelect
              ariaLabel="默认 OCR"
              showCheck={false}
              className="w-full shrink-0 @sm:w-[clamp(156px,26%,220px)]"
              value={defaultOcrEngine === "rapidocr" ? "RapidOCR" : "微信 OCR"}
              options={["微信 OCR", "RapidOCR"]}
              onChange={(value) => setDefaultOcrEngine(value === "RapidOCR" ? "rapidocr" : "wechat")}
            />
          </div>
          <OcrSettings />
        </Card>
      </section>

      <section className="preferences-section space-y-2.5" aria-labelledby="preferences-other-title">
        <header className="preferences-section-heading px-1">
          <h2 id="preferences-other-title" className="text-xs font-medium tracking-[0.01em] text-muted-foreground">
            其他
          </h2>
        </header>
        <Card className="preferences-section-rows overflow-hidden">
          <div className="preference-setting-row flex min-h-[52px] flex-wrap items-center justify-between gap-4 px-4 py-2.5">
            <div className="min-w-0">
              <strong className="text-[13px] font-medium text-foreground">启动时自动运行</strong>
            </div>
            <Switch
              aria-label="启动时自动运行"
              checked={autostart}
              disabled={autostartBusy}
              onCheckedChange={(checked) => void updateAutostart(checked)}
            />
          </div>
        </Card>
        {autostartError && (
          <p className="notice rounded-[10px] border border-destructive/20 bg-destructive/8 px-3.5 py-2.5 text-xs text-destructive" role="alert">
            {autostartError}
          </p>
        )}
      </section>
    </div>
  );
}
