import { Loader2, Scan } from "lucide-react";
import { applyTranslationStreamUpdate, mergeTranslationSnapshot } from "../lib/translationSnapshots";
import type { TargetLanguage } from "../lib/providerCatalog";
import type { ProviderId } from "../lib/providerTypes";
import { isTauriDesktop, nativeInvoke, useUserPreferences } from "../hooks/useUserPreferences";
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { cursorPosition, getCurrentWindow } from "@tauri-apps/api/window";
import {
  type Translation,
  type TranslationError,
  type TranslationStreamUpdate,
  type ActiveProviderChanged,
  settingsProvider,
  NO_ENABLED_PROVIDER_NOTICE,
  SETTINGS_PROVIDERS,
  withCustomProviderIdentity,
  translationResultKey,
  modelChoiceKey,
  DEFAULT_PROVIDER_ID,
  orderedProviderIds,
  orderProviderResults,
  containsCjk,
  normalizeSourceText,
} from "../lib/providerCatalog";
import {
  BrandMark,
  ModelPicker,
  preferenceNoticeMessage,
  Icon,
  ProviderSetupNotice,
  ExpandableText,
  QuickTranslateIcon,
  ReturnToFloatIcon,
} from "../components/sharedUI";
import { TranslationProviderCard } from "../components/translation/TranslationProviderCard";
import { useAdaptiveTranslationWindow } from "../hooks/useAdaptiveTranslationWindow";
import { useWindowDrag } from "../hooks/useWindowDrag";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Separator } from "@/components/ui/separator";
import { ActionTooltip, TooltipProvider } from "@/components/ui/tooltip";

type ProviderSummary = { providerId: ProviderId; vendorName: string; models: string[]; error: string | null };

async function writeClipboardText(content: string) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(content);
    return;
  }
  const area = document.createElement("textarea");
  area.value = content;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  document.execCommand("copy");
  document.body.removeChild(area);
}

function TranslationNotice({
  notice,
  className,
  onOpenError,
}: {
  notice: string;
  className: string;
  onOpenError: (message: string) => void;
}) {
  if (notice === NO_ENABLED_PROVIDER_NOTICE) {
    return (
      <div className={className}>
        <ProviderSetupNotice onOpenError={onOpenError} />
      </div>
    );
  }
  return (
    <p
      className={cn(
        "notice rounded-[10px] border border-border-strong/65 bg-surface-subtle px-3.5 py-2.5 text-xs text-foreground/75",
        className,
      )}
      role="status"
    >
      {notice}
    </p>
  );
}

export function MainWindow() {
  const [result, setResult] = useState<Translation | null>(null);
  const [text, setText] = useState("");
  const {
    keepOnTop,
    quickTranslateProvider,
    quickTranslateModel,
    sourceFontSize,
    translationFontSize,
    providerOrder,
    screenshotShortcut,
    setKeepOnTop,
    preferencesError,
  } = useUserPreferences();
  const [hasApiKey, setHasApiKey] = useState(false);
  const [activeProviderId, setActiveProviderId] = useState<ProviderId>(DEFAULT_PROVIDER_ID);
  const [activeProviderModel, setActiveProviderModel] = useState(SETTINGS_PROVIDERS[0].model);
  const [enabledProviderIds, setEnabledProviderIds] = useState<ProviderId[]>([]);
  const [enabledProviderModels, setEnabledProviderModels] = useState<Partial<Record<ProviderId, string[]>>>({});
  const [enabledProviderNames, setEnabledProviderNames] = useState<Partial<Record<ProviderId, string>>>({});
  const [quickTranslateProviderId, setQuickTranslateProviderId] = useState<ProviderId>(DEFAULT_PROVIDER_ID);
  const [quickTranslateModelName, setQuickTranslateModelName] = useState(SETTINGS_PROVIDERS[0].model);
  const [loading, setLoading] = useState(false);
  const [screenshotPhase, setScreenshotPhase] = useState("idle");
  const [switchingResultKeys, setSwitchingResultKeys] = useState<string[]>([]);
  const directionChangeRequests = useRef(new Map<string, { revision: number }>());
  const [refreshingResultKeys, setRefreshingResultKeys] = useState<string[]>([]);
  const refreshingRequests = useRef(new Set<string>());
  const [copiedResultKey, setCopiedResultKey] = useState<string | null>(null);
  const copyFeedbackTimerRef = useRef<number | null>(null);
  const [expandedProviderIds, setExpandedProviderIds] = useState<string[]>([DEFAULT_PROVIDER_ID]);
  const [showQuickTranslate, setShowQuickTranslate] = useState(false);
  // Prepare the result view while capture hides the window; cancellation restores the draft.
  const quickTranslateVisible = showQuickTranslate && screenshotPhase === "idle";
  const [notice, setNotice] = useState("");
  const latestRequestId = useRef(0);
  const providerLoadVersion = useRef(0);
  const snapshotRef = useRef<Translation | null>(null);
  const displayedRequestId = useRef<number | undefined>(undefined);
  const latestTranslationAttempt = useRef(0);
  const { beginWindowDrag, finishWindowDrag } = useWindowDrag();
  const providerOrderRef = useRef(providerOrder);
  const activationGraceUntilRef = useRef(0);
  const focusLossTimerRef = useRef<number | null>(null);
  const headerRef = useRef<HTMLElement>(null);
  const contentRef = useRef<HTMLElement>(null);
  const resultFlowRef = useRef<HTMLDivElement>(null);
  providerOrderRef.current = providerOrder;

  const {
    handleVisualStreamingChange,
    requestUserCollapseShrink,
    resetForNewBatch,
    followCard,
    getCardRefCallback,
  } = useAdaptiveTranslationWindow({
    headerRef,
    contentRef,
    resultFlowRef,
    result,
    loading,
    quickTranslateVisible,
    screenshotPhase,
    expandedProviderIds,
    notice,
    sourceFontSize,
    translationFontSize,
  });

  useEffect(() => {
    if (!isTauriDesktop()) return;
    let disposed = false;
    let focusCheckVersion = 0;
    let unlisten: (() => void) | undefined;
    const windowHandle = getCurrentWindow();
    const clearFocusLossTimer = () => {
      // Invalidate queries already in flight as well as pending timers.
      focusCheckVersion += 1;
      if (focusLossTimerRef.current !== null) {
        window.clearTimeout(focusLossTimerRef.current);
        focusLossTimerRef.current = null;
      }
    };
    const checkFocusLoss = () => {
      const version = focusCheckVersion;
      focusLossTimerRef.current = window.setTimeout(() => {
        focusLossTimerRef.current = null;
        if (disposed || version !== focusCheckVersion || keepOnTop || Date.now() < activationGraceUntilRef.current) return;
        void Promise.all([
          windowHandle.isFocused(),
          windowHandle.isMinimized(),
          cursorPosition(),
          windowHandle.outerPosition(),
          windowHandle.outerSize(),
        ])
          .then(([focused, minimized, cursor, position, size]) => {
            if (disposed || version !== focusCheckVersion || keepOnTop || focused || minimized || Date.now() < activationGraceUntilRef.current) return;
            const insideWindow =
              cursor.x >= position.x &&
              cursor.x < position.x + size.width &&
              cursor.y >= position.y &&
              cursor.y < position.y + size.height;
            if (!insideWindow) void nativeInvoke<void>("minimize_window").catch(() => undefined);
          })
          .catch(() => undefined);
      }, Math.max(250, activationGraceUntilRef.current - Date.now()));
    };
    void windowHandle
      .onFocusChanged(({ payload: focused }) => {
        if (disposed) return;
        if (focused) {
          activationGraceUntilRef.current = Date.now() + 400;
          clearFocusLossTimer();
          void nativeInvoke<Translation | null>("get_latest_translation")
            .then((snapshot) => {
              if (disposed || !snapshot || (snapshot.requestId ?? 0) < latestRequestId.current) return;
              applyTranslationSnapshot(snapshot);
            })
            .catch(() => undefined);
          return;
        }
        if (!keepOnTop) {
          clearFocusLossTimer();
          checkFocusLoss();
        }
      })
      .then((remove) => {
        if (disposed) {
          remove();
        } else {
          unlisten = remove;
        }
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      clearFocusLossTimer();
      unlisten?.();
    };
  }, [keepOnTop]);

  useEffect(
    () => () => {
      if (copyFeedbackTimerRef.current !== null) window.clearTimeout(copyFeedbackTimerRef.current);
    },
    [],
  );

  function acceptRequest(requestId?: number) {
    if (requestId !== undefined && requestId < latestRequestId.current) return false;
    if (requestId !== undefined) latestRequestId.current = requestId;
    return true;
  }

  function translationIsPending(snapshot: Translation) {
    return snapshot.results.length > 0 && snapshot.results.some((item) => Boolean(item.streaming) || (!item.translation && !item.error));
  }

  function applyTranslationStream(update: TranslationStreamUpdate) {
    if (!acceptRequest(update.requestId)) return;
    const next = applyTranslationStreamUpdate(snapshotRef.current, update);
    if (!next || next === snapshotRef.current) return;
    snapshotRef.current = next;
    const orderedSnapshot = { ...next, results: orderProviderResults(next.results, providerOrderRef.current) };
    setResult(orderedSnapshot);
    setLoading(translationIsPending(orderedSnapshot));
  }

  function applyTranslationSnapshot(snapshot: Translation) {
    const isNewRequest = displayedRequestId.current !== snapshot.requestId;
    if (!acceptRequest(snapshot.requestId)) return;
    const merged = mergeTranslationSnapshot(snapshotRef.current, snapshot);
    if (merged === snapshotRef.current) return;
    snapshotRef.current = merged;
    // Unlock each model as soon as its new revision is accepted, even while it is translating.
    for (const [key, pending] of directionChangeRequests.current) {
      const row = merged.results.find((item) => `${merged.requestId}:${translationResultKey(item)}` === key);
      if (!row || (row.revision ?? 0) > pending.revision) directionChangeRequests.current.delete(key);
    }
    setSwitchingResultKeys([...directionChangeRequests.current.keys()]);
    const orderedSnapshot = { ...merged, results: orderProviderResults(merged.results, providerOrderRef.current) };
    const providerId = orderedSnapshot.results[0]?.providerId ?? DEFAULT_PROVIDER_ID;
    setActiveProviderId(providerId);
    if (orderedSnapshot.results[0]?.model) setActiveProviderModel(orderedSnapshot.results[0].model);
    setResult(orderedSnapshot);
    if (isNewRequest) {
      resetForNewBatch(orderedSnapshot.results[0] ? translationResultKey(orderedSnapshot.results[0]) : null);
      setExpandedProviderIds(orderedSnapshot.results.map(translationResultKey));
      setShowQuickTranslate(false);
      setScreenshotPhase("idle");
      displayedRequestId.current = snapshot.requestId;
    }
    setLoading(translationIsPending(orderedSnapshot));
    setNotice("");
  }

  async function loadEnabledProviders(providerIds: ProviderId[]) {
    const version = ++providerLoadVersion.current;
    const orderedIds = orderedProviderIds(providerOrderRef.current, providerIds);
    setEnabledProviderIds(orderedIds);
    const loaded = await nativeInvoke<ProviderSummary[]>("get_provider_summaries", { providers: orderedIds });
    if (version !== providerLoadVersion.current) return;
    const entries = loaded ?? [];
    const failed = entries.filter((entry) => entry.error).length;
    if (failed) setNotice(`${failed} 个供应商配置读取失败，其余模型仍可使用。`);
    setEnabledProviderModels(
      Object.fromEntries(entries.flatMap(({ providerId, models }) => (models.length ? [[providerId, models]] : []))),
    );
    setEnabledProviderNames(
      Object.fromEntries(
        entries.flatMap(({ providerId, vendorName }) => (vendorName?.trim() ? [[providerId, vendorName.trim()]] : [])),
      ),
    );
    setHasApiKey(entries.some(({ models }) => models.length > 0));
  }

  useEffect(() => {
    if (!isTauriDesktop()) {
      setNotice("当前是普通浏览器预览，无法保存 API Key 或调用翻译。请使用 Tauri 桌面窗口。");
      return;
    }
    let disposed = false;
    void nativeInvoke<ProviderId[]>("get_enabled_providers")
      .then((providerIds) => {
        const enabled = providerIds ?? [];
        if (enabled[0]) setActiveProviderId(enabled[0]);
        return loadEnabledProviders(enabled);
      })
      .catch((error) => setNotice(String(error)));
    const startedListener = listen<Translation>("translation-started", (event) => {
      activationGraceUntilRef.current = Date.now() + 400;
      applyTranslationSnapshot(event.payload);
    });
    const screenshotListener = listen<string>("screenshot-status", ({ payload }) => {
      // OCR finishing does not mean the new translation batch is ready yet.
      setScreenshotPhase((phase) => (payload === "idle" && phase === "recognizing" ? "preparing" : payload));
    });
    const screenshotErrorListener = listen<TranslationError>("screenshot-error", ({ payload }) => {
      if (payload.requestId >= latestRequestId.current) {
        setScreenshotPhase("idle");
        setNotice(payload.message);
      }
    });
    const streamListener = listen<TranslationStreamUpdate>("translation-stream", (event) => {
      applyTranslationStream(event.payload);
    });
    const resultListener = listen<Translation>("translation-result", (event) => {
      activationGraceUntilRef.current = Date.now() + 400;
      applyTranslationSnapshot(event.payload);
    });
    const errorListener = listen<TranslationError>("translation-error", (event) => {
      if (!acceptRequest(event.payload.requestId)) return;
      activationGraceUntilRef.current = Date.now() + 400;
      setLoading(false);
      setNotice(event.payload.message);
    });
    const windowListener = listen("translation-window:open", () => {
      activationGraceUntilRef.current = Date.now() + 500;
      setShowQuickTranslate(false);
      setNotice("");
    });
    const quickTranslateListener = listen("quick-translate:open", () => {
      activationGraceUntilRef.current = Date.now() + 500;
      setShowQuickTranslate(true);
      setNotice("");
    });
    const activeProviderListener = listen<ActiveProviderChanged>("active-provider-changed", (event) => {
      setActiveProviderId(event.payload.providerId);
      setActiveProviderModel(event.payload.model);
      setExpandedProviderIds([event.payload.providerId]);
      setHasApiKey(true);
    });
    const enabledProvidersListener = listen<ProviderId[]>("enabled-providers-changed", (event) => {
      const enabled = event.payload ?? [];
      if (enabled[0]) setActiveProviderId(enabled[0]);
      void loadEnabledProviders(enabled).catch((error) => setNotice(String(error)));
    });
    const initialTranslation = nativeInvoke<Translation | null>("get_latest_translation")
      .then((snapshot) => {
        if (!disposed && snapshot) applyTranslationSnapshot(snapshot);
      })
      .catch(() => undefined);
    // Restore the previous result before replaying activation. Otherwise a late
    // snapshot could switch a recreated quick-translation window back to results.
    void Promise.all([
      startedListener,
      screenshotListener,
      screenshotErrorListener,
      streamListener,
      resultListener,
      errorListener,
      windowListener,
      quickTranslateListener,
      activeProviderListener,
      enabledProvidersListener,
      initialTranslation,
    ])
      .then(() => {
        if (!disposed) return nativeInvoke<void>("translation_window_ready");
      })
      .catch((error) => {
        if (!disposed) setNotice(String(error));
      });
    return () => {
      disposed = true;
      providerLoadVersion.current += 1;
      finishWindowDrag();
      void startedListener.then((remove) => remove());
      void screenshotListener.then((remove) => remove());
      void screenshotErrorListener.then((remove) => remove());
      void streamListener.then((remove) => remove());
      void resultListener.then((remove) => remove());
      void errorListener.then((remove) => remove());
      void windowListener.then((remove) => remove());
      void quickTranslateListener.then((remove) => remove());
      void activeProviderListener.then((remove) => remove());
      void enabledProvidersListener.then((remove) => remove());
    };
  }, []);

  useEffect(() => {
    if (!isTauriDesktop() || !result || !translationIsPending(result)) return;
    let disposed = false;
    let pending = false;
    const timer = window.setInterval(() => {
      if (pending) return;
      pending = true;
      void nativeInvoke<Translation | null>("get_latest_translation")
        .then((snapshot) => {
          if (disposed || !snapshot || snapshot.requestId !== result.requestId) return;
          applyTranslationSnapshot(snapshot);
        })
        .catch(() => undefined)
        .finally(() => {
          pending = false;
        });
    }, 1500);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [result]);

  useEffect(() => {
    const message = preferenceNoticeMessage(preferencesError);
    if (message) setNotice(message);
  }, [preferencesError]);

  useEffect(() => {
    const preferredModels = quickTranslateProvider ? enabledProviderModels[quickTranslateProvider] ?? [] : [];
    if (quickTranslateProvider && preferredModels.length) {
      setQuickTranslateProviderId(quickTranslateProvider);
      setQuickTranslateModelName(
        quickTranslateModel && preferredModels.includes(quickTranslateModel) ? quickTranslateModel : preferredModels[0],
      );
      return;
    }
    const fallbackProvider = enabledProviderIds.find((providerId) => (enabledProviderModels[providerId]?.length ?? 0) > 0);
    if (!fallbackProvider) return;
    setQuickTranslateProviderId(fallbackProvider);
    setQuickTranslateModelName((current) =>
      enabledProviderModels[fallbackProvider]?.includes(current) ? current : enabledProviderModels[fallbackProvider]![0],
    );
  }, [enabledProviderIds, enabledProviderModels, quickTranslateModel, quickTranslateProvider]);

  useEffect(() => {
    setEnabledProviderIds((current) => orderedProviderIds(providerOrder, current));
    setResult((current) => (current ? { ...current, results: orderProviderResults(current.results, providerOrder) } : current));
  }, [providerOrder]);

  async function translate() {
    if (!text.trim()) return;
    if (quickTranslateChoices.length === 0) {
      setNotice(NO_ENABLED_PROVIDER_NOTICE);
      return;
    }
    const attempt = latestTranslationAttempt.current + 1;
    latestTranslationAttempt.current = attempt;
    setLoading(true);
    setNotice("");
    setExpandedProviderIds(enabledProviderIds);
    try {
      const translated = await nativeInvoke<Translation>("translate_text", {
        text,
        provider: quickTranslateProviderId,
        model: quickTranslateModelName,
      });
      if (attempt !== latestTranslationAttempt.current || !acceptRequest(translated.requestId)) return;
      applyTranslationSnapshot(translated);
    } catch (error) {
      // Superseded requests must not change the new batch's loading/error state.
      if (attempt === latestTranslationAttempt.current && !String(error).includes("已被更新的请求替代")) {
        setNotice(String(error));
        setLoading(false);
      }
    }
  }

  async function switchTarget(providerId: ProviderId, model: string, targetLanguage: TargetLanguage) {
    if (!result?.requestId) return;
    const requestId = result.requestId;
    const resultKey = translationResultKey({ providerId, model });
    const switchKey = `${requestId}:${resultKey}`;
    const row = result.results.find((item) => translationResultKey(item) === resultKey);
    if (!row || directionChangeRequests.current.has(switchKey) || row.targetLanguage === targetLanguage) return;
    const pending = { revision: row.revision ?? 0 };
    followCard(resultKey);
    directionChangeRequests.current.set(switchKey, pending);
    setSwitchingResultKeys([...directionChangeRequests.current.keys()]);
    setNotice("");
    try {
      const translated = await nativeInvoke<Translation>("change_translation_target", {
        requestId,
        provider: providerId,
        model,
        targetLanguage,
      });
      applyTranslationSnapshot(translated);
    } catch (error) {
      if (
        directionChangeRequests.current.get(switchKey) === pending &&
        latestRequestId.current === requestId &&
        !String(error).includes("已被更新的请求替代")
      ) {
        setNotice(String(error));
      }
    } finally {
      if (directionChangeRequests.current.get(switchKey) === pending) directionChangeRequests.current.delete(switchKey);
      setSwitchingResultKeys([...directionChangeRequests.current.keys()]);
    }
  }

  async function refreshModel(providerId: ProviderId, model: string) {
    if (!result?.requestId) return;
    const requestId = result.requestId;
    const resultKey = translationResultKey({ providerId, model });
    const refreshKey = `${requestId}:${resultKey}`;
    const target = result.results.find((item) => translationResultKey(item) === resultKey);
    if (!target || target.streaming || (!target.translation && !target.error) || refreshingRequests.current.has(refreshKey)) return;
    refreshingRequests.current.add(refreshKey);
    followCard(resultKey);
    setRefreshingResultKeys([...refreshingRequests.current]);
    setNotice("");
    try {
      const translated = await nativeInvoke<Translation>("retranslate_model", { requestId, provider: providerId, model });
      applyTranslationSnapshot(translated);
    } catch (error) {
      if (latestRequestId.current === requestId && !String(error).includes("已被更新的请求替代")) setNotice(String(error));
    } finally {
      refreshingRequests.current.delete(refreshKey);
      setRefreshingResultKeys([...refreshingRequests.current]);
    }
  }

  async function copyTranslation(resultKey: string, translation: string) {
    try {
      await writeClipboardText(translation);
      setCopiedResultKey(resultKey);
      if (copyFeedbackTimerRef.current !== null) window.clearTimeout(copyFeedbackTimerRef.current);
      copyFeedbackTimerRef.current = window.setTimeout(() => {
        setCopiedResultKey((current) => (current === resultKey ? null : current));
        copyFeedbackTimerRef.current = null;
      }, 1500);
    } catch {
      setNotice("复制译文失败，请手动选中复制。");
    }
  }

  function openQuickTranslate() {
    setShowQuickTranslate(true);
    setNotice("");
  }

  function returnToFloatingTranslate() {
    setShowQuickTranslate(false);
    setNotice("");
  }

  function toggleQuickTranslate() {
    if (quickTranslateVisible) {
      returnToFloatingTranslate();
      return;
    }
    openQuickTranslate();
  }

  const runtimeProvider = (providerId: ProviderId) => {
    const provider = settingsProvider(providerId);
    const vendorName = enabledProviderNames[providerId];
    return provider && vendorName ? withCustomProviderIdentity(provider, vendorName) : provider;
  };
  const activeProviderDefinition = runtimeProvider(activeProviderId) ?? SETTINGS_PROVIDERS[0];
  const activeProvider = {
    ...activeProviderDefinition,
    model: enabledProviderModels[activeProviderId]?.[0] ?? activeProviderModel ?? activeProviderDefinition.model,
  };
  const quickTranslateChoices = enabledProviderIds.flatMap((providerId) => {
    const provider = runtimeProvider(providerId);
    return provider
      ? (enabledProviderModels[providerId] ?? []).map((model) => ({
          id: modelChoiceKey(providerId, model),
          providerId,
          model,
          vendor: provider.vendor,
        }))
      : [];
  });

  return (
    <TooltipProvider delayDuration={280}>
      <div className="floating-window-frame h-full w-full p-[10px]">
        <main className="app-shell flex h-full w-full flex-col overflow-hidden rounded-[20px] border border-border-strong/75 bg-canvas text-foreground shadow-[var(--shadow-floating-window)] dark:border-white/[0.11] dark:ring-1 dark:ring-inset dark:ring-white/[0.04]">
          <header
            ref={headerRef}
            className="titlebar flex h-10 shrink-0 select-none items-center justify-between gap-2 bg-canvas px-3.5"
            onMouseDown={beginWindowDrag}
            onMouseUp={finishWindowDrag}
          >
          <div className="titlebar-start flex min-w-0 items-center">
            <BrandMark
              className="app-icon size-[18px] shrink-0 text-[#09090b] dark:text-foreground"
              ariaLabel="Duuink 翻译图标"
            />
          </div>
          <div className="titlebar-actions flex items-center gap-0.5">
            <ActionTooltip label={`截图翻译（${screenshotShortcut}）`}>
              <button
                className="titlebar-icon-button inline-grid size-7 place-items-center rounded-[7px] text-foreground/72 transition-[color,background-color,transform] duration-150 hover:bg-accent hover:text-foreground active:scale-[0.94] disabled:pointer-events-none disabled:opacity-40"
                type="button"
                disabled={screenshotPhase !== "idle"}
                aria-label="截图翻译"
                onClick={() => void nativeInvoke<void>("screenshot_translate").catch((error) => setNotice(String(error)))}
              >
                <Scan className="ui-icon size-[15px]" strokeWidth={1.6} aria-hidden="true" />
              </button>
            </ActionTooltip>
            <ActionTooltip label={quickTranslateVisible ? "返回悬浮翻译" : "快速翻译"}>
              <button
                className={cn(
                  "titlebar-quick-action inline-grid size-7 place-items-center rounded-[7px] transition-[color,background-color,border-color,box-shadow,transform] duration-150 active:scale-[0.94]",
                  quickTranslateVisible
                    ? "is-active bg-card text-foreground shadow-[var(--shadow-control)] ring-1 ring-border-strong/75"
                    : "text-foreground/72 hover:bg-accent hover:text-foreground",
                )}
                type="button"
                onClick={toggleQuickTranslate}
                aria-label={quickTranslateVisible ? "返回悬浮翻译" : "快速翻译"}
              >
                {quickTranslateVisible ? <ReturnToFloatIcon /> : <QuickTranslateIcon />}
              </button>
            </ActionTooltip>
            <ActionTooltip label={keepOnTop ? "取消置顶" : "置顶"}>
              <button
                className={cn(
                  "titlebar-icon-button titlebar-pin inline-grid size-7 place-items-center rounded-[7px] transition-[color,background-color,border-color,box-shadow,transform] duration-150 active:scale-[0.94]",
                  keepOnTop
                    ? "is-active bg-card text-foreground shadow-[var(--shadow-control)] ring-1 ring-border-strong/75"
                    : "text-foreground/72 hover:bg-accent hover:text-foreground",
                )}
                type="button"
                onClick={() => setKeepOnTop(!keepOnTop)}
                aria-label={keepOnTop ? "取消置顶" : "置顶"}
                aria-pressed={keepOnTop}
              >
                <Icon name="pin" />
              </button>
            </ActionTooltip>
            <ActionTooltip label="设置">
              <button
                className="titlebar-icon-button inline-grid size-7 place-items-center rounded-[7px] text-foreground/72 transition-[color,background-color,transform] duration-150 hover:bg-accent hover:text-foreground active:scale-[0.94]"
                type="button"
                onClick={() => void nativeInvoke("open_settings_window").catch((error) => setNotice(String(error)))}
                aria-label="更多操作"
              >
                <Icon name="menu" />
              </button>
            </ActionTooltip>
            <Separator orientation="vertical" className="mx-1 h-3.5 bg-border-strong/80" />
            <ActionTooltip label="最小化">
              <button
                className="titlebar-icon-button titlebar-minimize inline-grid size-7 place-items-center rounded-[7px] text-foreground/72 transition-[color,background-color,transform] duration-150 hover:bg-accent hover:text-foreground active:scale-[0.94]"
                type="button"
                onClick={() => void nativeInvoke<void>("minimize_window").catch(() => undefined)}
                aria-label="最小化"
              >
                <Icon name="minimize" />
              </button>
            </ActionTooltip>
            <ActionTooltip label="关闭翻译窗口">
              <button
                className="titlebar-icon-button titlebar-close inline-grid size-7 place-items-center rounded-[7px] text-foreground/72 transition-[color,background-color,transform] duration-150 hover:bg-destructive/10 hover:text-destructive active:scale-[0.94]"
                type="button"
                onClick={() => void nativeInvoke("hide_window")}
                aria-label="关闭"
              >
                <Icon name="close" />
              </button>
            </ActionTooltip>
          </div>
        </header>

        <section
          ref={contentRef}
          className={cn(
            "content flex flex-1 flex-col overflow-y-auto bg-canvas",
            quickTranslateVisible
              ? "quick-content overflow-y-hidden px-3 pb-3 pt-1"
              : screenshotPhase === "idle" && result
                ? "p-0"
                : "px-3.5 py-3.5",
          )}
        >
          {quickTranslateVisible ? (
            <div className="quick-translate-page flex flex-1 flex-col gap-2.5">
              {!hasApiKey && <ProviderSetupNotice onOpenError={setNotice} />}
              <Card className="input-card flex flex-1 flex-col overflow-hidden rounded-[11px] transition-[color,background-color,border-color,box-shadow] duration-150 focus-within:border-foreground/35 focus-within:ring-[3px] focus-within:ring-ring/15">
                <textarea
                  autoComplete="off"
                  id="translation-input"
                  aria-label="输入文本"
                  className={cn(
                    "min-h-[120px] w-full flex-1 resize-none border-0 bg-transparent px-4 py-3.5 text-[var(--source-ink)] placeholder:text-foreground/45 focus:outline-none",
                    text.trim() && !containsCjk(text) ? "is-english translation-english" : "is-chinese",
                    /[A-Za-z]/.test(text) && "is-mixed-language",
                  )}
                  style={{ fontSize: `${sourceFontSize}px` }}
                  value={text}
                  onChange={(event) => setText(event.target.value)}
                  onKeyDown={(event) => {
                    if ((event.ctrlKey || event.metaKey) && event.key === "Enter" && !loading && text.trim()) {
                      event.preventDefault();
                      void translate();
                    }
                  }}
                  placeholder="输入要翻译的内容…"
                />
                <div className="quick-translate-action flex items-center justify-between gap-2 border-t border-border bg-surface-subtle/60 px-3 py-2">
                <div className="quick-model-picker flex min-w-0 items-center gap-2">
                  <ModelPicker
                    variant="ghost"
                    side="top"
                    value={modelChoiceKey(quickTranslateProviderId, quickTranslateModelName)}
                    choices={quickTranslateChoices}
                    onChange={(choice) => {
                      setQuickTranslateProviderId(choice.providerId);
                      setQuickTranslateModelName(choice.model);
                    }}
                    ariaLabel="选择翻译模型"
                    disabled={!quickTranslateChoices.length}
                  />
                  <span className="character-count shrink-0 text-[11px] tabular-nums text-foreground/60">
                    {text.length} 字符
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  {text.trim() && !loading && (
                    <kbd className="hidden items-center rounded-[5px] border border-border-strong/75 bg-card px-1.5 py-0.5 font-mono text-[10px] font-medium text-foreground/70 shadow-[0_1px_0_rgba(48,40,30,0.08)] sm:inline-flex">
                      Ctrl+Enter
                    </kbd>
                  )}
                  <Button
                    size="sm"
                    className="primary h-7 shrink-0 px-3 text-xs"
                    disabled={loading || !text.trim()}
                    onClick={() => void translate()}
                  >
                    {loading ? (
                      <>
                        <Loader2 className="size-3.5 animate-spin" strokeWidth={1.6} aria-hidden="true" />
                        翻译中…
                      </>
                    ) : (
                      "翻译"
                    )}
                  </Button>
                </div>
              </div>
            </Card>
          </div>
        ) : screenshotPhase !== "idle" ? (
          <div className="notice flex items-center gap-2 py-3 text-[13px] text-foreground/72" role="status">
            <Loader2 className="size-4 animate-spin text-foreground/70" strokeWidth={1.6} aria-hidden="true" />
            <span>{screenshotPhase === "recognizing" ? "正在本地识别截图文字…" : "正在准备截图翻译…"}</span>
          </div>
        ) : result ? (
          <div ref={resultFlowRef} className="translation-result-flow flex shrink-0 flex-col">
            <div className="translation-result flex flex-col">
              <section
                className="translation-source-section relative bg-canvas px-1.5 pt-3"
                aria-label="原文"
              >
                <div className="text-line">
                  <ExpandableText
                    kind="source"
                    text={normalizeSourceText(result.source)}
                    contentClassName="px-[13px]"
                    fontSize={sourceFontSize}
                    resetKey={result.requestId}
                    withDivider
                    onToggleExpand={(expanded) => {
                      if (!expanded) requestUserCollapseShrink();
                    }}
                  />
                </div>
              </section>

              <div
                className="provider-list space-y-2.5 px-1.5 pb-3 pt-3"
                data-provider-count={result.results.length}
              >
                {result.results.map((providerResult) => {
                  const providerDefinition = runtimeProvider(providerResult.providerId) ?? activeProvider;
                  const provider = { ...providerDefinition, model: providerResult.model || providerDefinition.model };
                  const resultKey = translationResultKey(providerResult);
                  const isOpen = expandedProviderIds.includes(resultKey);
                  const targetLanguage =
                    providerResult.targetLanguage ?? result.targetLanguage ?? (containsCjk(result.source) ? "en" : "zh");
                  const switching = switchingResultKeys.includes(`${result.requestId}:${resultKey}`);
                  const refreshing = refreshingResultKeys.includes(`${result.requestId}:${resultKey}`);
                  const isCopied = copiedResultKey === resultKey;
                  return (
                    <TranslationProviderCard
                      key={resultKey}
                      requestId={result.requestId}
                      source={result.source}
                      providerResult={providerResult}
                      provider={provider}
                      resultKey={resultKey}
                      isOpen={isOpen}
                      targetLanguage={targetLanguage}
                      loading={loading}
                      switching={switching}
                      refreshing={refreshing}
                      isCopied={isCopied}
                      translationFontSize={translationFontSize}
                      onCardElement={getCardRefCallback(resultKey)}
                      onVisualStreamingChange={handleVisualStreamingChange}
                      onExpandChange={(expanded) => {
                        if (!expanded) requestUserCollapseShrink();
                      }}
                      onToggleOpen={() => {
                        if (isOpen) requestUserCollapseShrink();
                        setExpandedProviderIds((ids) =>
                          isOpen ? ids.filter((id) => id !== resultKey) : [...ids, resultKey],
                        );
                      }}
                      onCopy={() => void copyTranslation(resultKey, providerResult.translation!)}
                      onSwitchTarget={() =>
                        void switchTarget(
                          providerResult.providerId,
                          providerResult.model,
                          targetLanguage === "zh" ? "en" : "zh",
                        )
                      }
                      onRefresh={() => void refreshModel(providerResult.providerId, providerResult.model)}
                    />
                  );
                })}
              </div>
            </div>
            {notice && <TranslationNotice notice={notice} className="mx-1.5 mb-3" onOpenError={setNotice} />}
          </div>
        ) : (
          <div className="floating-empty-state flex flex-1 flex-col items-center justify-center px-6 py-8 text-center">
            <div
              className="floating-empty-mark mb-4 inline-grid size-11 place-items-center rounded-2xl border border-border-strong/65 bg-card text-foreground/72 shadow-[var(--shadow-card)]"
              aria-hidden="true"
            >
              <QuickTranslateIcon />
            </div>
            <h1 className="mb-1 text-[15px] font-semibold tracking-tight text-foreground">选中文本即可翻译</h1>
            <p className="hint max-w-[260px] text-xs leading-relaxed text-foreground/68">
              点击选区旁的悬浮按钮开始翻译
            </p>
          </div>
        )}
        {notice &&
          !(!quickTranslateVisible && screenshotPhase === "idle" && result) &&
          !(quickTranslateVisible && !hasApiKey && notice === NO_ENABLED_PROVIDER_NOTICE) && (
            <TranslationNotice notice={notice} className="mt-3" onOpenError={setNotice} />
          )}
        </section>
      </main>
      </div>
    </TooltipProvider>
  );
}
