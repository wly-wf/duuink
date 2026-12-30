import { AlertCircle, Minus, Pencil, Plug, X } from "lucide-react";
import { AboutSettingsPage } from "../components/settings/AboutSettingsPage";
import { PreferencesSettingsPage } from "../components/settings/PreferencesSettingsPage";
import { ProxySettingsPage } from "../components/settings/ProxySettingsPage";
import { ShortcutSettings } from "../components/ShortcutSettings";
import { cn } from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { ActionTooltip, TooltipProvider } from "@/components/ui/tooltip";
import { isCustomProvider, type SettingsProviderId, type ProviderId, type GenericProviderId } from "../lib/providerTypes";
import { isTauriDesktop, nativeInvoke, useUserPreferences } from "../hooks/useUserPreferences";
import { type CSSProperties, memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ProviderWrites } from "../lib/providerWrites";
import { useLongPressReorder } from "../hooks/useLongPressReorder";
import { type SettingsPage, type SettingsProvider, type ProviderDraft, type ProviderConfigResponse, type ConnectionState, settingsProvider, SETTINGS_PROVIDERS, ALL_SETTINGS_PROVIDERS, createProviderDrafts, uniqueModels, withCustomProviderIdentity, modelsFromConfig, draftFromConfig, modelChoiceKey, orderProviders } from "../lib/providerCatalog";
import { BrandMark, ProviderIcon, InlineSelect, preferenceNoticeMessage, Icon, SearchIcon, ModelAddIcon, ModelRefreshIcon, DeleteIcon, AvailableModelsDialog, SettingsNavIcon, ApiKeyInput, useDialogLifecycle } from "../components/sharedUI";
import { useWindowDrag } from "../hooks/useWindowDrag";

const SETTINGS_NAV_ITEMS: { page: Exclude<SettingsPage, "generic">; label: string }[] = [
  { page: "preferences", label: "偏好设置" },
  { page: "providers", label: "供应商" },
  { page: "shortcuts", label: "快捷键" },
  { page: "proxy", label: "网络代理" },
  { page: "about", label: "关于" },
];

const SettingsTopbar = memo(function SettingsTopbar({ onClose }: { onClose: () => void }) {
  const { beginWindowDrag } = useWindowDrag();
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void nativeInvoke<boolean>("is_window_maximized")
      .then((maximized) => {
        if (!disposed) setIsMaximized(Boolean(maximized));
      })
      .catch(() => undefined);
    void listen<boolean>("window-maximized-changed", (event) => {
      if (!disposed) setIsMaximized(Boolean(event.payload));
    })
      .then((stopListening) => {
        if (disposed) stopListening();
        else unlisten = stopListening;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (isMaximized) document.documentElement.dataset.windowMaximized = "true";
    else delete document.documentElement.dataset.windowMaximized;
    return () => {
      delete document.documentElement.dataset.windowMaximized;
    };
  }, [isMaximized]);

  function toggleMaximize() {
    void nativeInvoke<boolean>("toggle_maximize_window")
      .then((maximized) => {
        if (typeof maximized === "boolean") setIsMaximized(maximized);
      })
      .catch(() => undefined);
  }

  return (
    <div
      className="settings-topbar col-span-2 flex h-11 select-none items-center justify-between border-b border-border bg-sidebar px-4"
      onMouseDown={beginWindowDrag}
      onDoubleClick={(event) => {
        if ((event.target as HTMLElement).closest("button, input, textarea, select, a")) return;
        toggleMaximize();
      }}
    >
      <div className="settings-brand flex min-w-0 items-center gap-2">
        <BrandMark className="app-icon size-[18px] shrink-0 text-[#09090b] dark:text-foreground" ariaLabel="Duuink 图标" />
        <div className="min-w-0">
          <strong className="block truncate text-[13.5px] font-semibold tracking-tight text-foreground">Duuink</strong>
        </div>
      </div>
      <div className="settings-window-actions flex shrink-0 items-center gap-1">
        <ActionTooltip label="最小化">
          <button
            type="button"
            className="settings-window-button settings-minimize-button inline-grid size-7 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-[0.94]"
            onClick={() => void nativeInvoke<void>("minimize_window").catch(() => undefined)}
            aria-label="最小化"
          >
            <Icon name="minimize" />
          </button>
        </ActionTooltip>
        <ActionTooltip label={isMaximized ? "还原" : "最大化"}>
          <button
            type="button"
            className="settings-window-button settings-maximize-button inline-grid size-7 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-[0.94]"
            onClick={toggleMaximize}
            aria-label={isMaximized ? "还原窗口" : "最大化"}
            aria-pressed={isMaximized}
          >
            <Icon name={isMaximized ? "restore" : "maximize"} />
          </button>
        </ActionTooltip>
        <ActionTooltip label="关闭设置">
          <button
            type="button"
            className="settings-close-button inline-grid size-7 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-destructive/10 hover:text-destructive active:scale-[0.94]"
            onClick={onClose}
            aria-label="关闭设置"
          >
            <Icon name="close" />
          </button>
        </ActionTooltip>
      </div>
    </div>
  );
});

export function SettingsWindow() {
  useEffect(() => {
    if (isTauriDesktop()) void nativeInvoke("settings_window_ready").catch((error) => console.error("Settings window ready failed:", error));
  }, []);
  const [settingsPage, setSettingsPage] = useState<SettingsPage>("preferences");
  const settingsMainRef = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (settingsMainRef.current) settingsMainRef.current.scrollTop = 0;
  }, [settingsPage]);
  const [selectedSettingsProviderId, setSelectedSettingsProviderId] = useState<SettingsProviderId>("deepseek");
  const [providerDrafts, setProviderDrafts] = useState<Record<SettingsProviderId, ProviderDraft>>(createProviderDrafts);
  const [connectionState, setConnectionState] = useState<ConnectionState>({ providerId: null, status: "idle", message: "" });
  const {
    quickTranslateProvider, quickTranslateModel,
    translationDirection, setTranslationDirection,
    defaultOcrEngine, setDefaultOcrEngine,
    selectionShortcut,
    screenshotShortcut,
    quickTranslateShortcut,
    themeMode, sourceFontSize, translationFontSize, proxyMode, proxyType, proxyHost, proxyPort,
    proxyUsername, proxyPassword, proxyBypass, proxyTestUrl, providerOrder,
    setQuickTranslateProvider, setQuickTranslateModel,
    setThemeMode, setSourceFontSize, setTranslationFontSize, setProxyMode, setProxyType, setProxyHost,
    setProxyPort, setProxyUsername, setProxyPassword, setProxyBypass, setProxyTestUrl, setProviderOrder,
    flushPreferenceUpdates,
    preferencesError,
  } = useUserPreferences();
  const [notice, setNotice] = useState("");
  const [providerSearch, setProviderSearch] = useState("");
  const [providerOrderPreview, setProviderOrderPreview] = useState<ProviderId[] | null>(null);
  const [providerContextMenu, setProviderContextMenu] = useState<{ providerId: GenericProviderId; x: number; y: number } | null>(null);
  const [deletingProviderId, setDeletingProviderId] = useState<GenericProviderId | null>(null);
  const [enabledProviderIds, setEnabledProviderIds] = useState<SettingsProviderId[]>([]);
  const [settingsEnabledProviderModels, setSettingsEnabledProviderModels] = useState<Partial<Record<ProviderId, string[]>>>({});
  const [addedGenericProviders, setAddedGenericProviders] = useState<GenericProviderId[]>([]);
  const [fetchedModels, setFetchedModels] = useState<Partial<Record<SettingsProviderId, string[]>>>({});
  const [fetchingProviderId, setFetchingProviderId] = useState<SettingsProviderId | null>(null);
  const [modelDialogProviderId, setModelDialogProviderId] = useState<SettingsProviderId | null>(null);
  const [modelFetchMessage, setModelFetchMessage] = useState<{ providerId: SettingsProviderId | null; message: string }>({ providerId: null, message: "" });
  const [modelFetchDetail, setModelFetchDetail] = useState<{ providerId: SettingsProviderId | null; message: string }>({ providerId: null, message: "" });
  const [testModels, setTestModels] = useState<Partial<Record<SettingsProviderId, string>>>({});
  const [testModelDialogProviderId, setTestModelDialogProviderId] = useState<SettingsProviderId | null>(null);
  const [testModelDialogSelection, setTestModelDialogSelection] = useState("");
  const [editingModel, setEditingModel] = useState<{ providerId: SettingsProviderId; index: number; value: string } | null>(null);
  const [addingModel, setAddingModel] = useState<{ providerId: SettingsProviderId; value: string } | null>(null);
  const connectionRequestId = useRef(0);
  const modelFetchRequestId = useRef(0);
  const providerWrites = useRef(new ProviderWrites());
  const initialConfigReads = useRef(new Map<SettingsProviderId, Promise<ProviderConfigResponse | null>>());
  const deletedCustomProviders = useRef(new Set<string>());
  const deletingProviders = useRef(new Set<ProviderId>());
  const providerAutoSavePending = useRef<Partial<Record<SettingsProviderId, { timer: number; commit: () => void }>>>({});
  const providerAutoSaveRequestIds = useRef<Partial<Record<SettingsProviderId, number>>>({});
  const providerDraftsRef = useRef(providerDrafts);
  const modelFetchButtonRef = useRef<HTMLButtonElement>(null);
  const modelDialogCloseRef = useRef<HTMLButtonElement>(null);
  const testModelButtonRef = useRef<HTMLButtonElement>(null);
  const testModelDialogCloseRef = useRef<HTMLButtonElement>(null);
  const editModelInputRef = useRef<HTMLInputElement>(null);
  const editModelButtonRef = useRef<HTMLButtonElement>(null);
  const providerContextMenuRef = useRef<HTMLDivElement>(null);
  const providerContextMenuActionRef = useRef<HTMLButtonElement>(null);
  const providerOrderPreviewRef = useRef<ProviderId[] | null>(null);
  const providerRowElementsRef = useRef(new Map<ProviderId, HTMLDivElement>());
  const providerRowRectsRef = useRef(new Map<ProviderId, DOMRect>());
  const providerRowAnimationsRef = useRef(new Map<ProviderId, Animation>());
  function readInitialProviderConfig(providerId: SettingsProviderId) {
    const pending = initialConfigReads.current.get(providerId);
    if (pending) return pending;
    const request = nativeInvoke<ProviderConfigResponse | null>("get_provider_config", { provider: providerId });
    initialConfigReads.current.set(providerId, request);
    void request.catch(() => {
      if (initialConfigReads.current.get(providerId) === request) initialConfigReads.current.delete(providerId);
    });
    return request;
  }
  providerDraftsRef.current = providerDrafts;
  useDialogLifecycle(Boolean(testModelDialogProviderId), closeTestModelDialog, testModelDialogCloseRef, testModelButtonRef);
  useDialogLifecycle(Boolean(editingModel || addingModel), closeModelNameDialog, editModelInputRef, editModelButtonRef);

  useEffect(() => {
    const message = preferenceNoticeMessage(preferencesError);
    if (message) setNotice(message);
  }, [preferencesError]);

  function flushProviderAutoSaves() {
    for (const [providerId, pending] of Object.entries(providerAutoSavePending.current) as [SettingsProviderId, { timer: number; commit: () => void } | undefined][]) {
      if (!pending) continue;
      window.clearTimeout(pending.timer);
      delete providerAutoSavePending.current[providerId];
      pending.commit();
    }
  }

  useEffect(() => {
    const flushOnUnload = () => {
      flushProviderAutoSaves();
      void flushPreferenceUpdates().catch(() => undefined);
    };
    window.addEventListener("beforeunload", flushOnUnload);
    return () => {
      window.removeEventListener("beforeunload", flushOnUnload);
      flushProviderAutoSaves();
    };
  }, []);

  useEffect(() => {
    if (!providerContextMenu) return;
    const frame = window.requestAnimationFrame(() => providerContextMenuActionRef.current?.focus());
    const closeOnPointerDown = (event: PointerEvent) => {
      if (!providerContextMenuRef.current?.contains(event.target as Node)) setProviderContextMenu(null);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setProviderContextMenu(null);
    };
    const closeMenu = () => setProviderContextMenu(null);
    document.addEventListener("pointerdown", closeOnPointerDown);
    document.addEventListener("keydown", closeOnEscape);
    document.addEventListener("scroll", closeMenu, true);
    window.addEventListener("resize", closeMenu);
    window.addEventListener("blur", closeMenu);
    return () => {
      window.cancelAnimationFrame(frame);
      document.removeEventListener("pointerdown", closeOnPointerDown);
      document.removeEventListener("keydown", closeOnEscape);
      document.removeEventListener("scroll", closeMenu, true);
      window.removeEventListener("resize", closeMenu);
      window.removeEventListener("blur", closeMenu);
    };
  }, [providerContextMenu]);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    void nativeInvoke<SettingsProviderId[]>("get_enabled_providers")
      .then((providers) => setEnabledProviderIds(providers ?? []))
      .catch((error) => setNotice(String(error)));
  }, []);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<SettingsProviderId[]>("enabled-providers-changed", (event) => setEnabledProviderIds(event.payload ?? []))
      .then((stopListening) => {
        if (disposed) stopListening();
        else unlisten = stopListening;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!isTauriDesktop() || !enabledProviderIds.length) {
      setSettingsEnabledProviderModels({});
      return;
    }
    let cancelled = false;
    void Promise.all(enabledProviderIds.map(async (providerId) => {
      const config = await readInitialProviderConfig(providerId);
      return config ? [providerId, modelsFromConfig(config)] as const : null;
    })).then((entries) => {
      if (!cancelled) setSettingsEnabledProviderModels(Object.fromEntries(entries.filter((entry): entry is readonly [ProviderId, string[]] => entry !== null && entry[1].length > 0)));
    }).catch((error) => {
      if (!cancelled) setNotice(String(error));
    });
    return () => { cancelled = true; };
  }, [enabledProviderIds]);

  const providerWithCustomName = (provider: SettingsProvider) => {
    const customName = isCustomProvider(provider.id) ? providerDrafts[provider.id]?.vendorName.trim() : "";
    return customName ? withCustomProviderIdentity(provider, customName) : provider;
  };
  const providerCollection = orderProviders(
    [...SETTINGS_PROVIDERS, ...addedGenericProviders.map((id) => settingsProvider(id)!)]
      .map(providerWithCustomName),
    providerOrderPreview ?? providerOrder,
  );
  const selectedSettingsProvider = providerCollection.find((provider) => provider.id === selectedSettingsProviderId)
    ?? providerWithCustomName(SETTINGS_PROVIDERS[0]);
  const selectedDraft = providerDrafts[selectedSettingsProvider.id];
  const filteredProviders = providerCollection.filter((provider) => {
    const query = providerSearch.trim().toLowerCase();
    return !query || `${provider.vendor} ${provider.model}`.toLowerCase().includes(query);
  });
  const isProviderPage = settingsPage === "providers" || settingsPage === "generic";
  const activeNavPage = isProviderPage ? "providers" : settingsPage;
  const reorder = useLongPressReorder<ProviderId>({
    items: providerCollection.map((provider) => provider.id),
    disabled: Boolean(providerSearch.trim()),
    getItemLabel: (providerId) => providerCollection.find((provider) => provider.id === providerId)?.vendor ?? providerId,
    onReorderStart: () => {
      const current = providerCollection.map((provider) => provider.id);
      providerOrderPreviewRef.current = current;
      setProviderOrderPreview(current);
      setProviderContextMenu(null);
    },
    onReorder: ({ fromIndex, toIndex }) => {
      const current = providerOrderPreviewRef.current ?? providerCollection.map((provider) => provider.id);
      const next = [...current];
      const [moved] = next.splice(fromIndex, 1);
      if (!moved) return;
      next.splice(toIndex, 0, moved);
      providerOrderPreviewRef.current = next;
      setProviderOrderPreview(next);
    },
    onReorderEnd: () => {
      const orderedVisible = providerOrderPreviewRef.current;
      providerOrderPreviewRef.current = null;
      setProviderOrderPreview(null);
      if (!orderedVisible) return;
      const visibleIds = new Set<string>(orderedVisible);
      setProviderOrder([...orderedVisible, ...providerOrder.filter((providerId) => !visibleIds.has(providerId))]);
    },
    onReorderCancel: () => {
      providerOrderPreviewRef.current = null;
      setProviderOrderPreview(null);
    },
  });

  useLayoutEffect(() => {
    const nextRects = new Map<ProviderId, DOMRect>();
    const isReordering = reorder.state.phase === "dragging" || reorder.state.phase === "keyboard";
    const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

    for (const provider of filteredProviders) {
      const element = providerRowElementsRef.current.get(provider.id);
      if (!element) continue;

      const runningAnimation = providerRowAnimationsRef.current.get(provider.id);
      const isPointerActive = reorder.state.phase === "dragging" && reorder.state.activeId === provider.id;
      if (isPointerActive) {
        runningAnimation?.cancel();
        nextRects.set(provider.id, element.getBoundingClientRect());
        continue;
      }
      if (!isReordering && runningAnimation) {
        nextRects.set(
          provider.id,
          providerRowRectsRef.current.get(provider.id) ?? element.getBoundingClientRect(),
        );
        continue;
      }
      let previousTop = providerRowRectsRef.current.get(provider.id)?.top;
      if (runningAnimation) {
        previousTop = element.getBoundingClientRect().top;
        runningAnimation.cancel();
      }

      const nextRect = element.getBoundingClientRect();
      nextRects.set(provider.id, nextRect);
      const deltaY = previousTop === undefined ? 0 : previousTop - nextRect.top;
      if (!isReordering || reduceMotion || Math.abs(deltaY) < 0.5 || typeof element.animate !== "function") continue;

      const scale = reorder.state.activeId === provider.id ? " scale(1.008)" : "";
      const animation = element.animate([
        { transform: `translate3d(0, ${deltaY}px, 0)${scale}` },
        { transform: `translate3d(0, 0, 0)${scale}` },
      ], {
        duration: 190,
        easing: "cubic-bezier(0.2, 0.8, 0.2, 1)",
      });
      providerRowAnimationsRef.current.set(provider.id, animation);
      const forgetAnimation = () => {
        if (providerRowAnimationsRef.current.get(provider.id) === animation) {
          providerRowAnimationsRef.current.delete(provider.id);
        }
      };
      animation.onfinish = forgetAnimation;
      animation.oncancel = forgetAnimation;
    }

    providerRowRectsRef.current = nextRects;
  }, [filteredProviders, reorder.state.activeId, reorder.state.phase]);

  useEffect(() => () => {
    providerRowAnimationsRef.current.forEach((animation) => animation.cancel());
    providerRowAnimationsRef.current.clear();
  }, []);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    let cancelled = false;
    void nativeInvoke<GenericProviderId[]>("get_custom_providers").then((ids) => Promise.all((ids ?? []).filter(isCustomProvider).map(async (id) => {
      const provider = settingsProvider(id)!;
      try {
        const config = await readInitialProviderConfig(provider.id);
        return config ? { provider, config } : null;
      } catch {
        return null;
      }
    }))).then((entries) => {
      if (cancelled) return;
      const configured = entries.filter((entry): entry is NonNullable<typeof entry> => entry !== null && !deletedCustomProviders.current.has(entry.provider.id));
      if (!configured.length) return;
      setAddedGenericProviders((current) => [...new Set([...current, ...configured.map(({ provider }) => provider.id as GenericProviderId)])]);
      setProviderDrafts((drafts) => configured.reduce((nextDrafts, { provider, config }) => ({
        ...nextDrafts,
        [provider.id]: nextDrafts[provider.id]?.saved ? nextDrafts[provider.id] : draftFromConfig(config, provider.vendor),
      }), drafts));
    }).catch((error) => { if (!cancelled) setNotice(String(error)); });
    return () => { cancelled = true; };
  }, []);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<string>("provider-config-created", (event) => {
      const provider = isCustomProvider(event.payload) ? settingsProvider(event.payload) : undefined;
      if (!provider) return;
      initialConfigReads.current.delete(provider.id);
      void Promise.all([
        nativeInvoke<ProviderConfigResponse | null>("get_provider_config", { provider: provider.id }),
        nativeInvoke<SettingsProviderId[]>("get_enabled_providers"),
      ]).then(([config, enabledIds]) => {
        if (disposed || !config) return;
        setAddedGenericProviders((providers) => providers.includes(provider.id as GenericProviderId) ? providers : [...providers, provider.id as GenericProviderId]);
        setProviderDrafts((drafts) => ({ ...drafts, [provider.id]: draftFromConfig(config, provider.vendor) }));
        setEnabledProviderIds(enabledIds);
        setSelectedSettingsProviderId(provider.id);
        setSettingsPage("generic");
        setNotice(`${config.vendorName || provider.vendor} 已添加${enabledIds.includes(provider.id) ? "。" : "，尚未启用，可使用开关启用。"}`);
      }).catch((error) => {
        if (!disposed) setNotice(String(error));
      });
    }).then((stopListening) => {
      if (disposed) stopListening();
      else unlisten = stopListening;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    if (providerDraftsRef.current[selectedSettingsProviderId]?.saved) return;
    let cancelled = false;
    const initialDraft = providerDraftsRef.current[selectedSettingsProviderId];
    void readInitialProviderConfig(selectedSettingsProviderId)
      .then((config) => {
        if (cancelled || !config || providerDraftsRef.current[selectedSettingsProviderId] !== initialDraft) return;
        setTestModels((models) => ({ ...models, [selectedSettingsProviderId]: config.model }));
        setProviderDrafts((drafts) => ({
          ...drafts,
          [selectedSettingsProviderId]: draftFromConfig(config, ALL_SETTINGS_PROVIDERS.find((item) => item.id === selectedSettingsProviderId)?.vendor ?? ""),
        }));
      })
      .catch(() => undefined);
    return () => { cancelled = true; };
  }, [selectedSettingsProviderId]);

  function switchSettingsPage(page: SettingsPage) {
    setEditingModel(null);
    setAddingModel(null);
    modelFetchRequestId.current += 1;
    setFetchingProviderId(null);
    setProviderContextMenu(null);
    setSettingsPage(page);
    setModelDialogProviderId(null);
    setNotice("");
    if (page === "providers" && !SETTINGS_PROVIDERS.some((provider) => provider.id === selectedSettingsProviderId)) {
      setSelectedSettingsProviderId(SETTINGS_PROVIDERS[0].id);
    }
  }

  function selectSettingsProvider(providerId: SettingsProviderId) {
    setEditingModel(null);
    setAddingModel(null);
    connectionRequestId.current += 1;
    modelFetchRequestId.current += 1;
    setProviderContextMenu(null);
    setFetchingProviderId(null);
    setModelDialogProviderId(null);
    setSelectedSettingsProviderId(providerId);
    if (settingsPage === "providers" || settingsPage === "generic") {
      setSettingsPage(isCustomProvider(providerId) ? "generic" : "providers");
    }
    setConnectionState({ providerId: null, status: "idle", message: "" });
    setModelFetchMessage({ providerId: null, message: "" });
    setModelFetchDetail({ providerId: null, message: "" });
    setNotice("");
  }

  function openAddProvider() {
    setModelDialogProviderId(null);
    setProviderContextMenu(null);
    setNotice("");
    void nativeInvoke("open_add_provider_window").catch((error) => setNotice(String(error)));
  }

  function showProviderContextMenu(providerId: SettingsProviderId, x: number, y: number) {
    if (!addedGenericProviders.includes(providerId as GenericProviderId)) {
      setProviderContextMenu(null);
      return;
    }
    const menuWidth = 168;
    const menuHeight = 48;
    const edge = 8;
    setProviderContextMenu({
      providerId: providerId as GenericProviderId,
      x: Math.max(edge, Math.min(x, window.innerWidth - menuWidth - edge)),
      y: Math.max(edge, Math.min(y, window.innerHeight - menuHeight - edge)),
    });
  }

  async function deleteCustomProvider(providerId: GenericProviderId) {
    const providerName = providerCollection.find((provider) => provider.id === providerId)?.vendor ?? "自定义供应商";
    cancelProviderAutoSave(providerId);
    deletingProviders.current.add(providerId);
    providerAutoSaveRequestIds.current[providerId] = (providerAutoSaveRequestIds.current[providerId] ?? 0) + 1;
    setDeletingProviderId(providerId);
    setNotice("");
    try {
      const providers = await providerWrites.current.run(providerId, () => nativeInvoke<SettingsProviderId[]>("delete_custom_provider", { provider: providerId }));
      deletedCustomProviders.current.add(providerId);
      setEnabledProviderIds(providers ?? []);
      setAddedGenericProviders((current) => current.filter((id) => id !== providerId));
      setProviderDrafts((drafts) => { const next = { ...drafts }; delete next[providerId]; return next; });
      setFetchedModels((current) => { const next = { ...current }; delete next[providerId]; return next; });
      setSettingsEnabledProviderModels((current) => { const next = { ...current }; delete next[providerId]; return next; });
      setTestModels((current) => { const next = { ...current }; delete next[providerId]; return next; });
      if (selectedSettingsProviderId === providerId) {
        setSelectedSettingsProviderId(SETTINGS_PROVIDERS[0].id);
        setSettingsPage("providers");
        setConnectionState({ providerId: null, status: "idle", message: "" });
      }
      setNotice(`${providerName} 已删除。`);
    } catch (error) {
      setNotice(String(error));
    } finally {
      deletingProviders.current.delete(providerId);
      setDeletingProviderId(null);
      setProviderContextMenu(null);
    }
  }

  function closeModelDialog() {
    setModelDialogProviderId(null);
  }

  function closeTestModelDialog() {
    setTestModelDialogProviderId(null);
    setTestModelDialogSelection("");
  }

  function toggleFetchedModel(providerId: SettingsProviderId, model: string) {
    const draft = providerDraftsRef.current[providerId];
    if (draft.models.includes(model) && uniqueModels(draft.models).length === 1) {
      setNotice("至少保留一个模型；如需停止翻译，请关闭供应商开关。");
      return;
    }
    const models = draft.models.includes(model)
      ? draft.models.filter((item) => item !== model)
      : [...draft.models, model];
    const nextDraft = { ...draft, model: models[0] ?? "", models };
    updateProviderDraft(providerId, nextDraft);
    scheduleProviderAutoSave(providerId, nextDraft);
  }

  function updateSelectedDraft<K extends keyof ProviderDraft>(field: K, value: ProviderDraft[K]) {
    const providerId = selectedSettingsProviderId;
    const nextDraft = { ...providerDraftsRef.current[providerId], [field]: value };
    updateProviderDraft(providerId, nextDraft);
    scheduleProviderAutoSave(providerId, nextDraft);
  }

  function addManualModel(button: HTMLButtonElement) {
    editModelButtonRef.current = button;
    setAddingModel({ providerId: selectedSettingsProviderId, value: "" });
  }

  function updateSelectedModel(index: number, value: string) {
    const providerId = selectedSettingsProviderId;
    const draft = providerDraftsRef.current[providerId];
    const models = draft.models.map((model, modelIndex) => modelIndex === index ? value : model);
    const nextDraft = { ...draft, model: models[0] ?? "", models };
    updateProviderDraft(providerId, nextDraft);
    scheduleProviderAutoSave(providerId, nextDraft);
  }

  function closeModelNameDialog() {
    setEditingModel(null);
    setAddingModel(null);
  }

  function saveModelName() {
    const dialog = editingModel ?? addingModel;
    if (!dialog || dialog.providerId !== selectedSettingsProviderId) return;
    const value = dialog.value.trim();
    if (!value) return;
    if (editingModel) {
      updateSelectedModel(editingModel.index, value);
    } else {
      const draft = providerDraftsRef.current[dialog.providerId];
      const models = [...draft.models, value];
      const nextDraft = { ...draft, model: models[0], models };
      updateProviderDraft(dialog.providerId, nextDraft);
      scheduleProviderAutoSave(dialog.providerId, nextDraft);
    }
    closeModelNameDialog();
  }

  function removeSelectedModel(index: number) {
    const providerId = selectedSettingsProviderId;
    const draft = providerDraftsRef.current[providerId];
    const models = draft.models.filter((_, modelIndex) => modelIndex !== index);
    if (draft.saved && uniqueModels(models).length === 0) {
      setNotice("至少保留一个模型；如需停止翻译，请关闭供应商开关。");
      return;
    }
    const nextDraft = { ...draft, model: models[0] ?? "", models };
    updateProviderDraft(providerId, nextDraft);
    scheduleProviderAutoSave(providerId, nextDraft);
  }

  function providerConfigPayload(provider: SettingsProvider, draft: ProviderDraft, models: string[]) {
    const payload: Record<string, unknown> = { provider: provider.id, apiKey: draft.apiKey, baseUrl: draft.baseUrl, model: models[0], models };
    if (isCustomProvider(provider.id)) payload.vendorName = draft.vendorName;
    return payload;
  }

  function updateProviderDraft(providerId: SettingsProviderId, draft: ProviderDraft) {
    providerDraftsRef.current = { ...providerDraftsRef.current, [providerId]: draft };
    setProviderDrafts((drafts) => ({ ...drafts, [providerId]: draft }));
  }

  function scheduleProviderAutoSave(providerId: SettingsProviderId, draft: ProviderDraft) {
    if (deletingProviders.current.has(providerId)) return;
    const pending = providerAutoSavePending.current[providerId];
    if (pending) window.clearTimeout(pending.timer);
    const models = uniqueModels(draft.models);
    if (!draft.baseUrl.trim() || !models.length) {
      setNotice("修改尚未保存：请填写接口地址，并至少保留一个有效模型。");
      delete providerAutoSavePending.current[providerId];
      return;
    }
    const commit = () => {
      void persistProviderDraft(providerId, draft, models);
    };
    const timer = window.setTimeout(() => {
      delete providerAutoSavePending.current[providerId];
      commit();
    }, 500);
    providerAutoSavePending.current[providerId] = { timer, commit };
  }

  function cancelProviderAutoSave(providerId: SettingsProviderId) {
    const pending = providerAutoSavePending.current[providerId];
    if (pending) window.clearTimeout(pending.timer);
    delete providerAutoSavePending.current[providerId];
  }

  async function persistProviderDraft(providerId: SettingsProviderId, draft: ProviderDraft, models: string[]) {
    const provider = settingsProvider(providerId);
    if (!provider) return;
    const requestId = (providerAutoSaveRequestIds.current[providerId] ?? 0) + 1;
    providerAutoSaveRequestIds.current[providerId] = requestId;
    try {
      await providerWrites.current.run(provider.id, () => nativeInvoke("save_provider_config", providerConfigPayload(provider, draft, models)));
      initialConfigReads.current.delete(provider.id);
      if (providerAutoSaveRequestIds.current[providerId] !== requestId) return;
      setProviderDrafts((drafts) => ({
        ...drafts,
        [providerId]: { ...drafts[providerId], saved: true },
      }));
      setNotice("");
      if (enabledProviderIds.includes(providerId)) {
        setSettingsEnabledProviderModels((current) => ({ ...current, [providerId]: models }));
      }
    } catch (error) {
      if (providerAutoSaveRequestIds.current[providerId] === requestId) setNotice(String(error));
    }
  }

  async function setSelectedProviderEnabled(enabled: boolean) {
    const provider = selectedSettingsProvider;
    const draft = providerDrafts[provider.id];
    try {
      if (enabled) {
        const models = uniqueModels(draft.models);
        if (!draft.baseUrl.trim() || !models.length) {
          setNotice("请先填写 API 地址，并至少添加一个模型。");
          return;
        }
        cancelProviderAutoSave(provider.id);
        await providerWrites.current.run(provider.id, () => nativeInvoke("save_provider_config", providerConfigPayload(provider, draft, models)));
        initialConfigReads.current.delete(provider.id);
        setProviderDrafts((drafts) => ({ ...drafts, [provider.id]: { ...drafts[provider.id], model: models[0], models, saved: true } }));
      }
      const providers = await providerWrites.current.run(provider.id, () => nativeInvoke<SettingsProviderId[]>("set_provider_enabled", { provider: provider.id, enabled }));
      setEnabledProviderIds(providers);
      setNotice("");
    } catch (error) {
      setNotice(String(error));
    }
  }

  async function openTestModelDialog() {
    const provider = selectedSettingsProvider;
    let models = uniqueModels(providerDrafts[provider.id].models);
    if (!models.length) {
      const config = await nativeInvoke<ProviderConfigResponse | null>("get_provider_config", { provider: provider.id }).catch(() => null);
      if (config) {
        const nextDraft = draftFromConfig(config, provider.vendor);
        models = uniqueModels(nextDraft.models);
        setProviderDrafts((drafts) => ({ ...drafts, [provider.id]: nextDraft }));
      }
    }
    if (!models.length) {
      setConnectionState({ providerId: provider.id, status: "error", message: "请先配置模型" });
      return;
    }
    const currentModel = testModels[provider.id];
    setTestModelDialogSelection(currentModel && models.includes(currentModel) ? currentModel : models[0]);
    setModelDialogProviderId(null);
    setTestModelDialogProviderId(provider.id);
  }

  async function testConnection(modelOverride?: string) {
    if (!modelOverride) {
      await openTestModelDialog();
      return;
    }
    const provider = selectedSettingsProvider;
    let draft = providerDrafts[provider.id];
    let models = uniqueModels(draft.models);
    let model = modelOverride;
    if (!model || !models.includes(model)) {
      const config = await nativeInvoke<ProviderConfigResponse | null>("get_provider_config", { provider: provider.id }).catch(() => null);
      if (config) {
        draft = draftFromConfig(config, provider.vendor);
        models = uniqueModels(draft.models);
        model = draft.model;
      }
    }
    if (!model || !models.includes(model)) {
      setConnectionState({ providerId: provider.id, status: "error", message: "请先配置并选择一个模型" });
      return;
    }
    const requestId = connectionRequestId.current + 1;
    connectionRequestId.current = requestId;
    setConnectionState({ providerId: provider.id, status: "testing", message: "正在发送测试请求…" });
    try {
      const result = await nativeInvoke<{ latencyMs: number; message: string }>("test_provider_connection", {
        provider: provider.id, apiKey: draft.apiKey, baseUrl: draft.baseUrl, model,
      });
      if (requestId !== connectionRequestId.current) return;
      setConnectionState({ providerId: provider.id, status: "success", message: `${result.message} · ${result.latencyMs} ms` });
    } catch (error) {
      if (requestId !== connectionRequestId.current) return;
      const message = String(error).replace(/\s+/g, " ").trim();
      setConnectionState({ providerId: provider.id, status: "error", message: message.length > 160 ? `${message.slice(0, 157)}…` : message });
    }
  }

  async function fetchProviderModels() {
    const provider = selectedSettingsProvider;
    const draft = providerDrafts[provider.id];
    if (!draft.baseUrl.trim()) {
      setModelFetchMessage({ providerId: provider.id, message: "请先填写 URL。" });
      return;
    }
    const requestId = modelFetchRequestId.current + 1;
    modelFetchRequestId.current = requestId;
    setModelDialogProviderId(provider.id);
    setFetchingProviderId(provider.id);
    setModelFetchMessage({ providerId: provider.id, message: "" });
    setModelFetchDetail({ providerId: provider.id, message: "" });
    try {
      const models = await nativeInvoke<string[]>("fetch_provider_models", {
        provider: provider.id,
        apiKey: draft.apiKey,
        baseUrl: draft.baseUrl,
      });
      if (requestId !== modelFetchRequestId.current) return;
      setFetchedModels((current) => ({ ...current, [provider.id]: models }));
      setModelFetchMessage({ providerId: provider.id, message: "" });
      setModelFetchDetail({ providerId: provider.id, message: "" });
    } catch (error) {
      if (requestId !== modelFetchRequestId.current) return;
      setModelFetchMessage({ providerId: provider.id, message: "获取模型列表失败" });
      setModelFetchDetail({ providerId: provider.id, message: String(error).replace(provider.id, provider.vendor) });
    } finally {
      if (requestId === modelFetchRequestId.current) setFetchingProviderId(null);
    }
  }

  function renderModelDialog() {
    if (!modelDialogProviderId) return renderTestModelDialog();
    const provider = providerCollection.find((item) => item.id === modelDialogProviderId);
    if (!provider) return null;
    const models = fetchedModels[provider.id] ?? [];
    const selectedModels = providerDrafts[provider.id]?.models ?? [];
    const isLoading = fetchingProviderId === provider.id;
    const fetchError = modelFetchDetail.providerId === provider.id ? modelFetchDetail.message : "";

    return <AvailableModelsDialog
      provider={provider}
      models={models}
      selectedModels={selectedModels}
      isLoading={isLoading}
      fetchError={fetchError}
      closeButtonRef={modelDialogCloseRef}
      restoreFocusRef={modelFetchButtonRef}
      onToggle={(model) => toggleFetchedModel(provider.id, model)}
      onClose={() => closeModelDialog()}
      onRetry={() => void fetchProviderModels()}
    />;
  }

  function renderTestModelDialog() {
    if (!testModelDialogProviderId) return null;
    const provider = providerCollection.find((item) => item.id === testModelDialogProviderId);
    if (!provider) return null;
    const models = uniqueModels(providerDrafts[provider.id]?.models ?? []);

    return (
      <Dialog open modal={false} onOpenChange={(nextOpen) => { if (!nextOpen) closeTestModelDialog(); }}>
        <DialogContent
          className="model-dialog-card test-model-dialog-card max-w-[400px] overflow-visible"
          aria-labelledby="test-model-dialog-title"
          backdropLabel="关闭测试模型窗口"
          onBackdropClick={closeTestModelDialog}
        >
          <DialogHeader>
            <div className="model-dialog-heading">
              <DialogTitle asChild>
                <h2 id="test-model-dialog-title">请选择要检测的模型</h2>
              </DialogTitle>
            </div>
            <Button
              ref={testModelDialogCloseRef}
              variant="ghost"
              size="icon"
              className="model-dialog-close"
              onClick={closeTestModelDialog}
              aria-label="关闭测试模型窗口"
              title="关闭"
            >
              <Icon name="close" />
            </Button>
          </DialogHeader>
          <div className="test-model-dialog-content p-5">
            <div className="test-model-select-field grid gap-1.5">
              <span className="text-xs font-medium text-foreground">选择模型</span>
              <InlineSelect
                portal={false}
                value={testModelDialogSelection}
                options={models}
                onChange={setTestModelDialogSelection}
                ariaLabel="选择测试模型"
              />
            </div>
          </div>
          <DialogFooter>
            <Button variant="secondary" size="sm" className="test-model-dialog-cancel" onClick={closeTestModelDialog}>
              取消
            </Button>
            <Button
              size="sm"
              onClick={() => {
                const model = testModelDialogSelection;
                setTestModels((current) => ({ ...current, [provider.id]: model }));
                closeTestModelDialog();
                void testConnection(model);
              }}
            >
              测试连接
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    );
  }

  function renderProviderDetails() {
    const isEnabledForTranslation = enabledProviderIds.includes(selectedSettingsProvider.id);
    const isFetchingModels = fetchingProviderId === selectedSettingsProvider.id;
    const showModelEditor = selectedDraft.models.length > 0;
    const configuredModelCount = selectedDraft.models.filter((model) => model.trim()).length;

    return (
      <div className="provider-detail-page @container h-full min-w-0 flex-1 overflow-y-auto bg-canvas px-5 py-6 @md:px-7 @md:py-7 @2xl:px-10 @2xl:py-8">
        <div className="mx-auto w-full max-w-[960px] space-y-6">
          <h1 className="sr-only">{settingsPage === "generic" ? "通用接口配置" : "厂商接口配置"}</h1>
          <div className="provider-detail-intro flex items-center justify-between gap-3 px-0.5">
            <div className="flex min-w-0 items-center gap-3">
              <ProviderIcon provider={selectedSettingsProvider} />
              <h2 className="truncate text-[16px] font-semibold tracking-tight text-foreground">
                {selectedSettingsProvider.vendor}
              </h2>
            </div>
            <Switch
              title={isEnabledForTranslation ? "从翻译中移除" : "加入翻译"}
              checked={isEnabledForTranslation}
              onCheckedChange={(checked) => void setSelectedProviderEnabled(checked)}
              aria-label="启用此翻译模型"
            />
          </div>

          <Card className="settings-form-card provider-config-card space-y-4 p-4 @md:p-5">
            <div className="settings-field-group grid min-w-0 gap-1.5">
              <div className="settings-label-row flex flex-wrap items-center justify-between gap-2">
                <label className="field-label text-xs font-medium text-muted-foreground" htmlFor="provider-api-key">
                  API Key
                </label>
                <Button
                  ref={testModelButtonRef}
                  variant="outline"
                  size="sm"
                  className="inline-test h-7 gap-1.5 px-2.5 text-xs font-normal"
                  onClick={() => void testConnection()}
                  disabled={connectionState.status === "testing"}
                >
                  <Plug className="size-3.5 text-muted-foreground" strokeWidth={1.5} aria-hidden="true" />
                  {connectionState.status === "testing" ? "测试中" : "测试连接"}
                </Button>
              </div>
              <ApiKeyInput
                key={selectedSettingsProvider.id}
                id="provider-api-key"
                value={selectedDraft.apiKey}
                onChange={(value) => updateSelectedDraft("apiKey", value)}
                placeholder={selectedDraft.saved ? "已保存，留空以保留当前 Key" : ""}
              />
              {connectionState.providerId === selectedSettingsProvider.id && connectionState.status !== "idle" && (
                <span
                  className={cn(
                    "connection-inline-result connection-field-result mt-0.5 inline-flex max-w-full w-fit items-center gap-1.5 truncate rounded-lg px-2.5 py-1 text-xs tabular-nums",
                    connectionState.status,
                    connectionState.status === "success" &&
                      "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300",
                    connectionState.status === "error" && "bg-destructive/10 text-destructive",
                    connectionState.status === "testing" && "bg-muted text-muted-foreground",
                  )}
                  role="status"
                  title={connectionState.message}
                >
                  {connectionState.message}
                </span>
              )}
            </div>

            <div className="settings-field-group grid min-w-0 gap-1.5">
              <label className="field-label text-xs font-medium text-muted-foreground" htmlFor="provider-base-url">
                API 地址
              </label>
              <Input
                autoComplete="off"
                id="provider-base-url"
                value={selectedDraft.baseUrl}
                onChange={(event) => updateSelectedDraft("baseUrl", event.target.value)}
                spellCheck={false}
                placeholder="填写服务地址或完整的 /chat/completions 地址"
              />
            </div>
          </Card>

          <section className="model-section provider-model-section space-y-2.5">
            <div className="model-section-header flex flex-wrap items-center justify-between gap-2 px-0.5">
              <div className="model-section-title flex items-center gap-2">
                <h3 className="text-xs font-medium tracking-[0.01em] text-muted-foreground">模型</h3>
                <Badge variant="secondary" className="tabular-nums">
                  {configuredModelCount}
                </Badge>
              </div>
              <div className="model-toolbar flex flex-wrap items-center gap-1.5">
                <ActionTooltip label="添加模型">
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label="添加模型"
                    aria-expanded={Boolean(addingModel)}
                    onClick={(event) => addManualModel(event.currentTarget)}
                  >
                    <ModelAddIcon />
                  </Button>
                </ActionTooltip>
                {modelFetchMessage.providerId === selectedSettingsProvider.id && modelFetchMessage.message && (
                  <span
                    className="model-fetch-message inline-flex max-w-[180px] items-center gap-1 truncate rounded-full bg-destructive/10 px-2.5 py-0.5 text-[11px] font-medium text-destructive ring-1 ring-inset ring-destructive/20"
                    role="status"
                    title={modelFetchMessage.message}
                  >
                    <AlertCircle className="model-fetch-message-icon size-3 shrink-0" strokeWidth={1.6} aria-hidden="true" />
                    <span className="truncate">{modelFetchMessage.message}</span>
                  </span>
                )}
                <Button
                  ref={modelFetchButtonRef}
                  variant="outline"
                  size="sm"
                  className="fetch-models h-7 gap-1.5 px-2.5 text-xs font-normal"
                  onClick={() => void fetchProviderModels()}
                  disabled={isFetchingModels}
                  aria-busy={isFetchingModels}
                >
                  <span className={cn(isFetchingModels && "animate-spin")}>
                    <ModelRefreshIcon />
                  </span>
                  <span>获取</span>
                </Button>
              </div>
            </div>

            {showModelEditor ? (
              <div className="model-group overflow-hidden rounded-xl border border-border bg-card shadow-[var(--shadow-card)]">
                <div className="model-group-heading border-b border-border bg-surface-subtle/80 px-4 py-2">
                  <strong className="text-[11px] font-medium text-muted-foreground">
                    {selectedSettingsProvider.vendor}
                  </strong>
                </div>
                <div
                  className={cn(
                    selectedDraft.models.length >= 4
                      ? "-mb-px grid grid-cols-1 @3xl:grid-cols-2"
                      : "divide-y divide-border",
                  )}
                >
                  {selectedDraft.models.map((model, index) => (
                    <div
                      className={cn(
                        "model-row flex min-w-0 items-center gap-2.5 bg-card px-4 py-2.5 transition-colors hover:bg-accent/55",
                        selectedDraft.models.length >= 4 && "border-b border-border @3xl:odd:border-r",
                      )}
                      key={index}
                    >
                      <ProviderIcon provider={selectedSettingsProvider} size="xs" />
                      <span className="model-name min-w-0 flex-1 truncate text-[13px] font-normal text-foreground">
                        {model}
                      </span>
                      <ActionTooltip label="编辑模型">
                        <button
                          type="button"
                          className="model-edit-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                          onClick={(event) => {
                            editModelButtonRef.current = event.currentTarget;
                            setEditingModel({ providerId: selectedSettingsProvider.id, index, value: model });
                          }}
                          aria-label={`编辑模型 ${model}`}
                        >
                          <Pencil className="size-3.5" strokeWidth={1.5} aria-hidden="true" />
                        </button>
                      </ActionTooltip>
                      <ActionTooltip label="移除模型">
                        <button
                          type="button"
                          className="model-remove-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-muted-foreground transition-colors hover:bg-destructive/10 hover:text-destructive"
                          onClick={() => removeSelectedModel(index)}
                          aria-label={`移除模型 ${model}`}
                        >
                          <Minus className="size-3.5" strokeWidth={1.6} aria-hidden="true" />
                        </button>
                      </ActionTooltip>
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <p className="rounded-xl border border-border bg-card/70 px-5 py-8 text-center text-xs text-muted-foreground shadow-[var(--shadow-card)]">
                暂无已配置模型，点击右上角「+」手动添加或点击「获取」拉取模型列表。
              </p>
            )}
          </section>
        </div>
      </div>
    );
  }

  function renderPreferencesPage() {
    const defaultModelChoices = enabledProviderIds.flatMap((providerId) => {
      const provider = providerCollection.find((item) => item.id === providerId);
      return provider ? (settingsEnabledProviderModels[providerId] ?? [provider.model]).map((model) => ({ id: modelChoiceKey(providerId, model), providerId, model, vendor: provider.vendor })) : [];
    });
    return <PreferencesSettingsPage
      defaultModelChoices={defaultModelChoices}
      quickTranslateProvider={quickTranslateProvider}
      quickTranslateModel={quickTranslateModel}
      setQuickTranslateProvider={setQuickTranslateProvider}
      setQuickTranslateModel={setQuickTranslateModel}
      translationDirection={translationDirection}
      setTranslationDirection={setTranslationDirection}
      themeMode={themeMode}
      setThemeMode={setThemeMode}
      sourceFontSize={sourceFontSize}
      translationFontSize={translationFontSize}
      setSourceFontSize={setSourceFontSize}
      setTranslationFontSize={setTranslationFontSize}
      defaultOcrEngine={defaultOcrEngine}
      setDefaultOcrEngine={setDefaultOcrEngine}
    />;
  }

  function renderProxyPage() {
    return <ProxySettingsPage
      proxyMode={proxyMode}
      proxyType={proxyType}
      proxyHost={proxyHost}
      proxyPort={proxyPort}
      proxyUsername={proxyUsername}
      proxyPassword={proxyPassword}
      proxyBypass={proxyBypass}
      proxyTestUrl={proxyTestUrl}
      setProxyMode={setProxyMode}
      setProxyType={setProxyType}
      setProxyHost={setProxyHost}
      setProxyPort={setProxyPort}
      setProxyUsername={setProxyUsername}
      setProxyPassword={setProxyPassword}
      setProxyBypass={setProxyBypass}
      setProxyTestUrl={setProxyTestUrl}
      flushPreferenceUpdates={flushPreferenceUpdates}
    />;
  }

  function renderAboutPage() {
    return <AboutSettingsPage />;
  }

  function renderProviderContextMenu() {
    if (!providerContextMenu) return null;
    const provider = providerCollection.find((item) => item.id === providerContextMenu.providerId);
    if (!provider) return null;
    const deleting = deletingProviderId === provider.id;
    return (
      <div
        ref={providerContextMenuRef}
        className="provider-context-menu fixed z-50 min-w-[148px] rounded-xl border border-border bg-popover p-1 shadow-[var(--shadow-float)] animate-in fade-in-0 zoom-in-95 duration-120"
        role="menu"
        aria-label={`${provider.vendor} 操作`}
        style={{ left: providerContextMenu.x, top: providerContextMenu.y }}
      >
        <button
          ref={providerContextMenuActionRef}
          type="button"
          role="menuitem"
          className="provider-context-menu-delete flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium text-destructive transition-colors hover:bg-destructive/10 focus-visible:bg-destructive/10 focus-visible:outline-none disabled:opacity-50"
          onClick={() => void deleteCustomProvider(provider.id as GenericProviderId)}
          disabled={deleting}
          aria-label={`删除供应商 ${provider.vendor}`}
        >
          <DeleteIcon />
          <span>{deleting ? "删除中…" : "删除供应商"}</span>
        </button>
      </div>
    );
  }

  function renderEditModelDialog() {
    const dialog = editingModel ?? addingModel;
    if (!dialog) return null;
    const title = editingModel ? "编辑模型名称" : "新增模型";
    return (
      <Dialog open modal={false} onOpenChange={(nextOpen) => { if (!nextOpen) closeModelNameDialog(); }}>
        <DialogContent
          className="model-dialog-card edit-model-dialog-card max-w-[400px]"
          aria-labelledby="edit-model-dialog-title"
          backdropLabel={`关闭${title}窗口`}
          onBackdropClick={closeModelNameDialog}
        >
          <form
            autoComplete="off"
            onSubmit={(event) => {
              event.preventDefault();
              saveModelName();
            }}
          >
            <DialogHeader>
              <div className="model-dialog-heading">
                <DialogTitle asChild>
                  <h2 id="edit-model-dialog-title">{title}</h2>
                </DialogTitle>
              </div>
              <Button
                variant="ghost"
                size="icon"
                className="model-dialog-close"
                onClick={closeModelNameDialog}
                aria-label={`关闭${title}窗口`}
                title="关闭"
              >
                <Icon name="close" />
              </Button>
            </DialogHeader>
            <div className="edit-model-dialog-content grid gap-1.5 p-4">
              <label htmlFor="edit-model-name" className="text-xs font-medium text-foreground">
                模型名称
              </label>
              <Input
                autoComplete="off"
                ref={editModelInputRef}
                id="edit-model-name"
                value={dialog.value}
                onChange={(event) =>
                  editingModel
                    ? setEditingModel({ ...editingModel, value: event.target.value })
                    : setAddingModel({ ...addingModel!, value: event.target.value })
                }
                spellCheck={false}
              />
            </div>
            <DialogFooter>
              <Button
                variant="secondary"
                size="sm"
                className="test-model-dialog-cancel"
                onClick={closeModelNameDialog}
              >
                取消
              </Button>
              <Button type="submit" size="sm" disabled={!dialog.value.trim()}>
                保存
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    );
  }

  function renderProviderColumn() {
    const draggedProvider =
      reorder.state.phase === "dragging" && reorder.state.activeId
        ? providerCollection.find((provider) => provider.id === reorder.state.activeId) ?? null
        : null;
    const draggedProviderEnabled = draggedProvider ? enabledProviderIds.includes(draggedProvider.id) : false;
    const dragOverlayStyle = reorder.state.dragOverlay
      ? ({
          "--provider-overlay-x": `${reorder.state.dragOverlay.left}px`,
          "--provider-overlay-y": `${reorder.state.dragOverlay.top}px`,
          width: `${reorder.state.dragOverlay.width}px`,
          height: `${reorder.state.dragOverlay.height}px`,
        } as CSSProperties)
      : undefined;

    return (
      <aside className="settings-provider-column flex h-full w-[clamp(184px,26cqw,280px)] shrink-0 flex-col border-r border-border bg-surface-subtle">
        <div className="p-2.5 pb-2">
          <div className="provider-search relative flex items-center">
            <SearchIcon className="provider-search-icon pointer-events-none absolute left-2.5 size-3.5 text-muted-foreground" />
            <Input
              autoComplete="off"
              aria-label="搜索供应商或分组"
              value={providerSearch}
              onChange={(event) => setProviderSearch(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape" && providerSearch) {
                  event.stopPropagation();
                  setProviderSearch("");
                }
              }}
              placeholder="搜索供应商或分组"
              className={cn(
                "h-8 rounded-lg border-border/80 bg-card pl-8 text-xs shadow-none focus-visible:border-foreground/35 focus-visible:bg-card",
                providerSearch && "pr-7",
              )}
            />
            {providerSearch && (
              <button
                type="button"
                className="absolute right-1.5 inline-grid size-5 place-items-center rounded-[5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                onClick={() => setProviderSearch("")}
                aria-label="清空搜索"
                title="清空"
              >
                <X className="size-3" strokeWidth={1.75} aria-hidden="true" />
              </button>
            )}
          </div>
        </div>

        <div className="provider-list-heading flex items-center justify-between px-3.5 py-1.5 text-[11px] font-medium text-muted-foreground">
          <span>可用接口</span>
          <strong className="font-medium tabular-nums text-muted-foreground">
            {filteredProviders.length}
          </strong>
        </div>

        <nav
          className={cn(
            "provider-list-nav flex-1 space-y-1 overflow-y-auto px-2.5 pb-2.5",
            reorder.state.phase === "dragging" && "is-pointer-dragging",
          )}
          aria-label="供应商列表"
        >
          {filteredProviders.map((provider) => {
            const enabled = enabledProviderIds.includes(provider.id);
            const isCustom = addedGenericProviders.includes(provider.id as GenericProviderId);
            const isSelected = provider.id === selectedSettingsProvider.id;
            const isPressing = reorder.state.activeId === provider.id && reorder.state.phase === "pressing";
            const isPointerPlaceholder = reorder.state.activeId === provider.id && reorder.state.phase === "dragging";
            const isDragging = reorder.state.activeId === provider.id && reorder.state.phase === "keyboard";
            const isOver =
              reorder.state.phase === "keyboard" &&
              reorder.state.overId === provider.id &&
              reorder.state.activeId !== provider.id;
            const reorderProps = reorder.getItemProps<HTMLButtonElement>(provider.id);
            return (
              <div
                className={cn(
                  "provider-list-row rounded-lg transition-transform duration-150",
                  isPressing && "is-pressing scale-[0.98]",
                  isPointerPlaceholder && "is-placeholder opacity-35",
                  isDragging && "is-dragging ring-1 ring-foreground/30",
                  isOver && "is-over bg-accent",
                )}
                key={provider.id}
                ref={(element) => {
                  if (element) providerRowElementsRef.current.set(provider.id, element);
                  else providerRowElementsRef.current.delete(provider.id);
                }}
              >
                <button
                  type="button"
                  className={cn(
                    "provider-list-item flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] transition-[color,background-color,border-color,box-shadow] duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
                    isSelected
                      ? "is-selected bg-card font-medium text-foreground shadow-[var(--shadow-control)] ring-1 ring-border/80"
                      : "text-muted-foreground hover:bg-accent/80 hover:text-foreground",
                  )}
                  {...reorderProps}
                  onClick={() => selectSettingsProvider(provider.id)}
                  onContextMenu={(event) => {
                    if (!isCustom) {
                      setProviderContextMenu(null);
                      return;
                    }
                    event.preventDefault();
                    showProviderContextMenu(provider.id, event.clientX, event.clientY);
                  }}
                  onKeyDown={(event) => {
                    reorderProps.onKeyDown(event);
                    if (event.defaultPrevented) return;
                    if (!isCustom || !(event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) return;
                    event.preventDefault();
                    const rect = event.currentTarget.getBoundingClientRect();
                    showProviderContextMenu(provider.id, rect.left + 28, rect.bottom - 4);
                  }}
                  aria-haspopup={isCustom ? "menu" : undefined}
                  aria-expanded={isCustom ? providerContextMenu?.providerId === provider.id : undefined}
                >
                  <ProviderIcon provider={provider} size="xs" />
                  <span className="provider-list-copy min-w-0 flex-1 truncate">
                    <strong className="block truncate text-[13px] font-medium">{provider.vendor}</strong>
                  </span>
                  <span
                    className={cn(
                      "provider-list-status-dot size-[7px] shrink-0 rounded-full transition-colors",
                      enabled ? "is-enabled bg-emerald-500 ring-2 ring-emerald-500/20" : "bg-black/14 dark:bg-white/16",
                    )}
                    aria-hidden="true"
                  />
                  <span className="sr-only">{enabled ? "已启用" : "未启用"}</span>
                </button>
              </div>
            );
          })}
        </nav>

        {draggedProvider && dragOverlayStyle && (
          <div
            className="provider-list-row provider-drag-overlay"
            style={dragOverlayStyle}
            aria-hidden="true"
          >
            <div
              className={cn(
                "provider-list-item flex items-center gap-2.5 rounded-lg border border-border bg-popover px-2.5 py-2 shadow-[var(--shadow-float)] backdrop-blur-md",
                draggedProvider.id === selectedSettingsProvider.id && "is-selected bg-card text-foreground",
              )}
            >
              <ProviderIcon provider={draggedProvider} size="xs" />
              <span className="provider-list-copy min-w-0 flex-1 truncate">
                <strong className="block truncate text-[13px] font-medium">{draggedProvider.vendor}</strong>
              </span>
              <span
                className={cn(
                  "provider-list-status-dot size-[7px] shrink-0 rounded-full",
                  draggedProviderEnabled ? "is-enabled bg-emerald-500 ring-2 ring-emerald-500/20" : "bg-black/14 dark:bg-white/16",
                )}
              />
            </div>
          </div>
        )}

        <span className="sr-only" role="status" {...reorder.liveRegionProps} />
        <div className="provider-column-footer border-t border-border p-2.5">
          <Button
            variant="outline"
            size="sm"
            className="provider-add-button h-8 w-full justify-center rounded-lg text-xs font-normal text-muted-foreground hover:text-foreground"
            onClick={() => openAddProvider()}
          >
            ＋ 添加自定义供应商
          </Button>
        </div>
      </aside>
    );
  }

  function renderSettingsContent() {
    switch (settingsPage) {
      case "providers":
      case "generic":
        return (
          <div className="settings-provider-page flex h-full min-h-0 min-w-0 items-stretch">
            {renderProviderColumn()}
            {renderProviderDetails()}
          </div>
        );
      case "preferences":
        return renderPreferencesPage();
      case "shortcuts":
        return (
          <div className="mx-auto w-full max-w-[960px] space-y-2.5">
            <header className="preferences-section-heading px-0.5">
              <h2 className="text-xs font-medium text-muted-foreground">快捷键</h2>
            </header>
            <ShortcutSettings
              shortcut={selectionShortcut}
              screenshotShortcut={screenshotShortcut}
              quickTranslateShortcut={quickTranslateShortcut}
            />
          </div>
        );
      case "proxy":
        return renderProxyPage();
      case "about":
        return renderAboutPage();
    }
  }

  const flushPreferenceUpdatesRef = useRef(flushPreferenceUpdates);
  flushPreferenceUpdatesRef.current = flushPreferenceUpdates;
  const closeSettingsWindow = useCallback(() => {
    flushProviderAutoSaves();
    void flushPreferenceUpdatesRef.current().catch(() => undefined);
    void nativeInvoke("hide_settings_window");
  }, []);

  const isProviderWorkspace = settingsPage === "providers" || settingsPage === "generic";

  return (
    <TooltipProvider delayDuration={280}>
      <main className="app-shell settings-window-shell flex h-full w-full flex-col overflow-hidden bg-canvas text-foreground">
        <section className="settings-shell settings-shell-single grid h-full grid-cols-[clamp(152px,18vw,224px)_minmax(0,1fr)] grid-rows-[44px_minmax(0,1fr)] overflow-hidden">
          <SettingsTopbar onClose={closeSettingsWindow} />

          <aside className="settings-nav-panel flex min-w-0 flex-col overflow-y-auto border-r border-border bg-sidebar p-2.5">
            <nav className="settings-primary-nav flex flex-col gap-1" aria-label="设置分类">
              {SETTINGS_NAV_ITEMS.map(({ page, label }) => {
                const active = activeNavPage === page;
                return (
                  <button
                    key={page}
                    type="button"
                    className={cn(
                      "relative flex h-[34px] min-w-0 items-center gap-2.5 rounded-lg px-2.5 text-[13px] transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] active:scale-[0.985] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
                      active
                        ? "is-active bg-card font-medium text-foreground shadow-[var(--shadow-control)] ring-1 ring-border/80 before:absolute before:left-0 before:top-1/2 before:h-3.5 before:w-[2.5px] before:-translate-y-1/2 before:rounded-r-full before:bg-brand-accent"
                        : "font-normal text-muted-foreground hover:bg-accent/85 hover:text-foreground",
                    )}
                    onClick={() => switchSettingsPage(page)}
                  >
                    <SettingsNavIcon name={page} />
                    <span className="truncate">{label}</span>
                  </button>
                );
              })}
            </nav>
          </aside>

          <section
            ref={settingsMainRef}
            className={cn(
              "settings-main @container min-h-0 min-w-0 bg-canvas",
              isProviderWorkspace
                ? "flex flex-col overflow-hidden p-0"
                : "overflow-y-auto px-5 py-6 @md:px-7 @md:py-7 @3xl:px-10 @3xl:py-8",
            )}
          >
            <div className={cn("settings-content-page", isProviderWorkspace ? "min-h-0 min-w-0 flex-1" : "w-full min-w-0")}>
              {renderSettingsContent()}
            </div>
            {notice && (
              <p
                className={cn(
                  "notice mt-4 rounded-[10px] border border-border bg-card px-3.5 py-2.5 text-xs text-muted-foreground shadow-[var(--shadow-card)]",
                  isProviderWorkspace ? "mx-5 mb-4 @md:mx-7" : "mx-auto w-full max-w-[960px]",
                )}
                role="status"
              >
                {notice}
              </p>
            )}
          </section>

          {renderModelDialog()}
          {renderEditModelDialog()}
          {renderProviderContextMenu()}
        </section>
      </main>
    </TooltipProvider>
  );
}
