import { mergeTranslationSnapshot } from "../lib/translationSnapshots";
import type { TargetLanguage } from "../lib/providerCatalog";
import type { ProviderId } from "../lib/providerTypes";
import { isTauriDesktop, nativeInvoke, useUserPreferences } from "../hooks/useUserPreferences";
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { cursorPosition, getCurrentWindow } from "@tauri-apps/api/window";
import appIcon from "../../src-tauri/icons/tray-icon.svg";
import { type Translation, type TranslationError, type ActiveProviderChanged, settingsProvider, NO_ENABLED_PROVIDER_NOTICE, SETTINGS_PROVIDERS, withCustomProviderIdentity, translationResultKey, modelChoiceKey, DEFAULT_PROVIDER_ID, orderedProviderIds, orderProviderResults, containsCjk, translationLanguageClass, normalizeSourceText } from "../lib/providerCatalog";
import { ProviderIcon, ModelPicker, preferenceNoticeMessage, Icon, ProviderSetupNotice, ExpandableText, QuickTranslateIcon, ReturnToFloatIcon, ModelRefreshIcon } from "../components/sharedUI";
import { useWindowDrag } from "../hooks/useWindowDrag";

type ProviderSummary = { providerId: ProviderId; vendorName: string; models: string[]; error: string | null };

export function MainWindow() {
  const [result, setResult] = useState<Translation | null>(null);
  const [text, setText] = useState("");
  const { keepOnTop, quickTranslateProvider, quickTranslateModel, providerOrder, screenshotShortcut, setKeepOnTop, preferencesError } = useUserPreferences();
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
  providerOrderRef.current = providerOrder;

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
            const insideWindow = cursor.x >= position.x
              && cursor.x < position.x + size.width
              && cursor.y >= position.y
              && cursor.y < position.y + size.height;
            if (!insideWindow) void nativeInvoke<void>("minimize_window").catch(() => undefined);
          })
          .catch(() => undefined);
      }, Math.max(250, activationGraceUntilRef.current - Date.now()));
    };
    void windowHandle.onFocusChanged(({ payload: focused }) => {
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
    }).then((remove) => {
      if (disposed) {
        remove();
      } else {
        unlisten = remove;
      }
    }).catch(() => undefined);
    return () => {
      disposed = true;
      clearFocusLossTimer();
      unlisten?.();
    };
  }, [keepOnTop]);

  function acceptRequest(requestId?: number) {
    if (requestId !== undefined && requestId < latestRequestId.current) return false;
    if (requestId !== undefined) latestRequestId.current = requestId;
    return true;
  }

  function translationIsPending(snapshot: Translation) {
    return snapshot.results.length > 0
      && snapshot.results.some((item) => !item.translation && !item.error);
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
    setEnabledProviderModels(Object.fromEntries(entries.flatMap(({ providerId, models }) => models.length ? [[providerId, models]] : [])));
    setEnabledProviderNames(Object.fromEntries(entries.flatMap(({ providerId, vendorName }) => vendorName?.trim() ? [[providerId, vendorName.trim()]] : [])));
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
      setScreenshotPhase((phase) => payload === "idle" && phase === "recognizing" ? "preparing" : payload);
    });
    const screenshotErrorListener = listen<TranslationError>("screenshot-error", ({ payload }) => {
      if (payload.requestId >= latestRequestId.current) {
        setScreenshotPhase("idle");
        setNotice(payload.message);
      }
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
    void Promise.all([startedListener, screenshotListener, screenshotErrorListener,
      resultListener, errorListener, windowListener, quickTranslateListener,
      activeProviderListener, enabledProvidersListener, initialTranslation])
      .then(() => { if (!disposed) return nativeInvoke<void>("translation_window_ready"); })
      .catch((error) => { if (!disposed) setNotice(String(error)); });
    return () => {
      disposed = true;
      providerLoadVersion.current += 1;
      finishWindowDrag();
      void startedListener.then((remove) => remove());
      void screenshotListener.then((remove) => remove());
      void screenshotErrorListener.then((remove) => remove());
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
        .finally(() => { pending = false; });
    }, 1500);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [result]);

  useEffect(() => {
    const message = preferenceNoticeMessage(preferencesError);
    if (message) setNotice(message);
  }, [preferencesError]);

  useEffect(() => {
    const preferredModels = quickTranslateProvider ? enabledProviderModels[quickTranslateProvider] ?? [] : [];
    if (quickTranslateProvider && preferredModels.length) {
      setQuickTranslateProviderId(quickTranslateProvider);
      setQuickTranslateModelName(quickTranslateModel && preferredModels.includes(quickTranslateModel) ? quickTranslateModel : preferredModels[0]);
      return;
    }
    const fallbackProvider = enabledProviderIds.find((providerId) => (enabledProviderModels[providerId]?.length ?? 0) > 0);
    if (!fallbackProvider) return;
    setQuickTranslateProviderId(fallbackProvider);
    setQuickTranslateModelName((current) => enabledProviderModels[fallbackProvider]?.includes(current) ? current : enabledProviderModels[fallbackProvider]![0]);
  }, [enabledProviderIds, enabledProviderModels, quickTranslateModel, quickTranslateProvider]);

  useEffect(() => {
    setEnabledProviderIds((current) => orderedProviderIds(providerOrder, current));
    setResult((current) => current ? { ...current, results: orderProviderResults(current.results, providerOrder) } : current);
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
      const translated = await nativeInvoke<Translation>("translate_text", { text, provider: quickTranslateProviderId, model: quickTranslateModelName });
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
    directionChangeRequests.current.set(switchKey, pending);
    setSwitchingResultKeys([...directionChangeRequests.current.keys()]);
    setNotice("");
    try {
      const translated = await nativeInvoke<Translation>("change_translation_target", { requestId, provider: providerId, model, targetLanguage });
      applyTranslationSnapshot(translated);
    } catch (error) {
      if (directionChangeRequests.current.get(switchKey) === pending && latestRequestId.current === requestId
          && !String(error).includes("已被更新的请求替代")) setNotice(String(error));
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
    if (!target || (!target.translation && !target.error) || refreshingRequests.current.has(refreshKey)) return;
    refreshingRequests.current.add(refreshKey);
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
  const activeProvider = { ...activeProviderDefinition, model: enabledProviderModels[activeProviderId]?.[0] ?? activeProviderModel ?? activeProviderDefinition.model };
  const quickTranslateChoices = enabledProviderIds.flatMap((providerId) => {
    const provider = runtimeProvider(providerId);
    return provider ? (enabledProviderModels[providerId] ?? []).map((model) => ({ id: modelChoiceKey(providerId, model), providerId, model, vendor: provider.vendor })) : [];
  });
  return <main className="app-shell">
    <header className="titlebar" onMouseDown={beginWindowDrag} onMouseUp={finishWindowDrag}>
      <div className="titlebar-start">
        <img className="app-icon" src={appIcon} alt="AI Translate 翻译图标" />
        <span className="app-name">AI Translate</span>
      </div>
      <div className="titlebar-actions">
        <button className="titlebar-icon-button" type="button" disabled={screenshotPhase !== "idle"}
          aria-label="截图翻译" title={`截图翻译（${screenshotShortcut}，拖动框选，Esc 取消）`}
          onClick={() => void nativeInvoke<void>("screenshot_translate").catch((error) => setNotice(String(error)))}>
          <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M8 3H4a1 1 0 0 0-1 1v4m13-5h4a1 1 0 0 1 1 1v4M3 16v4a1 1 0 0 0 1 1h4m13-5v4a1 1 0 0 1-1 1h-4M8 8h8v8H8z" /></svg>
        </button>
        <button className={`titlebar-quick-action${quickTranslateVisible ? " is-active" : ""}`} type="button" onClick={toggleQuickTranslate} aria-label={quickTranslateVisible ? "返回悬浮翻译" : "快速翻译"} title={quickTranslateVisible ? "返回悬浮翻译" : "快速翻译"}>
          {quickTranslateVisible ? <ReturnToFloatIcon /> : <QuickTranslateIcon />}
        </button>
        <button className={`titlebar-icon-button titlebar-pin${keepOnTop ? " is-active" : ""}`} type="button" onClick={() => setKeepOnTop(!keepOnTop)} aria-label={keepOnTop ? "取消置顶" : "置顶"} aria-pressed={keepOnTop} title={keepOnTop ? "取消置顶" : "置顶"}>
          <Icon name="pin" />
        </button>
        <button className="titlebar-icon-button" onClick={() => void nativeInvoke("open_settings_window").catch((error) => setNotice(String(error)))} aria-label="更多操作">
          <Icon name="menu" />
        </button>
        <button className="titlebar-icon-button titlebar-minimize" type="button" onClick={() => void nativeInvoke<void>("minimize_window").catch(() => undefined)} aria-label="最小化" title="最小化">
          <Icon name="minimize" />
        </button>
        <button className="titlebar-icon-button titlebar-close" type="button" onClick={() => void nativeInvoke("hide_window")} aria-label="关闭" title="关闭翻译窗口">
          <Icon name="close" />
        </button>
      </div>
    </header>
    <section className={`content${quickTranslateVisible ? " quick-content" : ""}`}>
      {quickTranslateVisible ? <div className="quick-translate-page">
        {!hasApiKey && <ProviderSetupNotice onOpenError={setNotice} />}
        <div className="quick-model-picker"><ModelPicker value={modelChoiceKey(quickTranslateProviderId, quickTranslateModelName)} choices={quickTranslateChoices} onChange={(choice) => { setQuickTranslateProviderId(choice.providerId); setQuickTranslateModelName(choice.model); }} ariaLabel="选择翻译模型" disabled={!quickTranslateChoices.length} /></div>
        <div className="input-card">
          <textarea autoComplete="off" id="translation-input" aria-label="输入文本" className={`${text.trim() && !containsCjk(text) ? "is-english" : "is-chinese"}${/[A-Za-z]/.test(text) ? " is-mixed-language" : ""}`} value={text} onChange={(event) => setText(event.target.value)} placeholder="输入要翻译的内容…" />
        </div>
        <div className="quick-translate-action"><span className="character-count">{text.length} 字符</span><button className="primary" disabled={loading || !text.trim()} onClick={() => void translate()}>{loading ? "翻译中…" : "翻译"}</button></div>
      </div> : screenshotPhase !== "idle" ? <div className="notice" role="status">
        {screenshotPhase === "recognizing" ? "正在本地识别截图文字…" : "正在准备截图翻译…"}
      </div> : result ? <div className="translation-result">
        <div className="provider-list">
          {result.results.map((providerResult) => {
            const providerDefinition = runtimeProvider(providerResult.providerId) ?? activeProvider;
            const provider = { ...providerDefinition, model: providerResult.model || providerDefinition.model };
            const resultKey = translationResultKey(providerResult);
            const isOpen = expandedProviderIds.includes(resultKey);
            const targetLanguage = providerResult.targetLanguage ?? result.targetLanguage ?? (containsCjk(result.source) ? "en" : "zh");
            const switching = switchingResultKeys.includes(`${result.requestId}:${resultKey}`);
            const directionLabel = `当前译为${targetLanguage === "zh" ? "中文" : "英文"}，切换为${targetLanguage === "zh" ? "英文" : "中文"}（仅此模型）`;
            return <article className={`provider-card${isOpen ? " is-open" : ""} is-active`} key={resultKey}>
              <div className="provider-card-header">
                <button className="provider-header" onClick={() => setExpandedProviderIds((ids) => isOpen ? ids.filter((id) => id !== resultKey) : [...ids, resultKey])} aria-expanded={isOpen}>
                  <ProviderIcon provider={provider} />
                  <span className="provider-heading"><strong>{provider.model}/{provider.vendor}</strong></span>
                </button>
                <button className="provider-direction-button" type="button"
                  aria-label={`${provider.vendor} 的 ${provider.model}：${directionLabel}`}
                  aria-busy={switching}
                  disabled={switching || !result.requestId}
                  title={switching ? "正在切换翻译方向…" : directionLabel}
                  onClick={() => void switchTarget(providerResult.providerId, providerResult.model, targetLanguage === "zh" ? "en" : "zh")}
                >
                  {/* Lucide Languages, ISC license; see assets/ui/NOTICE.md. */}
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="m5 8 6 6" />
                    <path d="m4 14 6-6 2-3" />
                    <path d="M2 5h12" />
                    <path d="M7 2h1" />
                    <path d="m22 22-5-10-5 10" />
                    <path d="M14 18h6" />
                  </svg>
                </button>
                <button className="provider-refresh-button" type="button" onClick={() => void refreshModel(providerResult.providerId, providerResult.model)} disabled={(!providerResult.translation && !providerResult.error) || refreshingResultKeys.includes(`${result.requestId}:${resultKey}`)} aria-label={`重新翻译 ${provider.vendor} 的 ${provider.model}`} title="重新翻译"><ModelRefreshIcon /></button>
                <button className="provider-collapse-button" type="button" onClick={() => setExpandedProviderIds((ids) => isOpen ? ids.filter((id) => id !== resultKey) : [...ids, resultKey])} aria-label={`${isOpen ? "收起" : "展开"} ${provider.vendor} 的 ${provider.model}`} aria-expanded={isOpen}><Icon name="chevron" /></button>
              </div>
              {isOpen && <div className="provider-body" aria-busy={!providerResult.translation && !providerResult.error && loading}>
                <div className="text-line"><ExpandableText kind="source" text={normalizeSourceText(result.source)} /></div>
                <div className="text-line translation-line">
                  {providerResult.translation
                    ? <div className="translation-reveal" key={providerResult.translation}>
                      <div className="translation-reveal-inner">
                        <ExpandableText kind="translation" text={providerResult.translation} textClassName={translationLanguageClass(result.source, targetLanguage)} />
                      </div>
                    </div>
                    : <div className="provider-placeholder" role="status" aria-live="polite"><span className="placeholder-dot" />{providerResult.error ?? (loading ? "翻译中…" : "翻译失败")}</div>}
                </div>
              </div>}
            </article>;
          })}
        </div>
      </div> : <div className="floating-empty-state">
        <div className="floating-empty-mark" aria-hidden="true"><QuickTranslateIcon /></div>
        <h1>选中文本即可翻译</h1>
        <p className="hint">点击选区旁的悬浮按钮开始翻译</p>
      </div>}{notice && !(quickTranslateVisible && !hasApiKey && notice === NO_ENABLED_PROVIDER_NOTICE) && (notice === NO_ENABLED_PROVIDER_NOTICE
        ? <ProviderSetupNotice onOpenError={setNotice} />
        : <p className="notice" role="status">{notice}</p>)}
    </section>
  </main>;
}

