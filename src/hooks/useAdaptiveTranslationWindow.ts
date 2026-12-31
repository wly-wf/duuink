import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriDesktop, nativeInvoke } from "./useUserPreferences";
import { type Translation, translationResultKey } from "../lib/providerCatalog";

type HeightFitResult = { resized: boolean; reachedBottom: boolean; targetOuterHeight: number };

const WINDOW_FRAME_AND_BORDER_VERTICAL_PX = 22;
const WINDOW_HEIGHT_SAFETY_BUFFER_PX = 2;
const QUICK_TRANSLATE_COMFORT_HEIGHT_PX = 380;

interface UseAdaptiveTranslationWindowOptions {
  headerRef: RefObject<HTMLElement | null>;
  contentRef: RefObject<HTMLElement | null>;
  resultFlowRef: RefObject<HTMLDivElement | null>;
  result: Translation | null;
  loading: boolean;
  quickTranslateVisible: boolean;
  screenshotPhase: string;
  expandedProviderIds: string[];
  notice: string;
  sourceFontSize: number;
  translationFontSize: number;
}

export function useAdaptiveTranslationWindow({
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
}: UseAdaptiveTranslationWindowOptions) {
  const cardElementsRef = useRef(new Map<string, HTMLElement>());
  const cardRefCallbacksRef = useRef(new Map<string, (element: HTMLElement | null) => void>());
  const manualResizedRef = useRef(false);
  const autoHeightInFlightRef = useRef(false);
  const queuedAutoHeightRef = useRef<{ height: number; allowShrink: boolean } | null>(null);
  const lastAutoHeightRef = useRef<number | null>(null);
  const reachedBottomRef = useRef(false);
  const pendingUserCollapseShrinkRef = useRef(false);
  const userScrollPausedRef = useRef(false);
  const followCardKeyRef = useRef<string | null>(null);
  const lastProgrammaticScrollTopRef = useRef(0);
  const programmaticScrollUntilRef = useRef(0);
  const scheduleFitRef = useRef<(() => void) | null>(null);

  const [visuallyStreamingKeys, setVisuallyStreamingKeys] = useState<string[]>([]);
  const [collapseShrinkTick, setCollapseShrinkTick] = useState(0);
  const isAnyVisuallyStreaming = loading || visuallyStreamingKeys.length > 0;

  // Keep live streaming/layout state in a ref so the ResizeObserver stays
  // attached across 60fps streaming updates instead of tearing down per frame.
  const liveStateRef = useRef({
    result,
    isAnyVisuallyStreaming,
    visuallyStreamingKeys,
    expandedProviderIds,
  });
  liveStateRef.current = {
    result,
    isAnyVisuallyStreaming,
    visuallyStreamingKeys,
    expandedProviderIds,
  };

  const handleVisualStreamingChange = useCallback((resultKey: string, streaming: boolean) => {
    setVisuallyStreamingKeys((current) => {
      const has = current.includes(resultKey);
      if (streaming && !has) return [...current, resultKey];
      if (!streaming && has) return current.filter((key) => key !== resultKey);
      return current;
    });
  }, []);

  const requestUserCollapseShrink = useCallback(() => {
    if (manualResizedRef.current) return;
    pendingUserCollapseShrinkRef.current = true;
    setCollapseShrinkTick((tick) => tick + 1);
  }, []);

  const resetForNewBatch = useCallback(
    (primaryCardKey: string | null) => {
      manualResizedRef.current = false;
      reachedBottomRef.current = false;
      lastAutoHeightRef.current = null;
      queuedAutoHeightRef.current = null;
      pendingUserCollapseShrinkRef.current = false;
      userScrollPausedRef.current = false;
      followCardKeyRef.current = primaryCardKey;
      lastProgrammaticScrollTopRef.current = 0;
      if (contentRef.current) contentRef.current.scrollTop = 0;
    },
    [contentRef],
  );

  const followCard = useCallback((cardKey: string) => {
    followCardKeyRef.current = cardKey;
    userScrollPausedRef.current = false;
  }, []);

  const getCardRefCallback = useCallback((resultKey: string) => {
    let callback = cardRefCallbacksRef.current.get(resultKey);
    if (!callback) {
      callback = (element: HTMLElement | null) => {
        if (element) cardElementsRef.current.set(resultKey, element);
        else cardElementsRef.current.delete(resultKey);
      };
      cardRefCallbacksRef.current.set(resultKey, callback);
    }
    return callback;
  }, []);

  useEffect(() => {
    const onManualResize = () => {
      manualResizedRef.current = true;
      queuedAutoHeightRef.current = null;
    };
    window.addEventListener("window-manual-resize", onManualResize);
    let disposed = false;
    let unlistenMoved: (() => void) | undefined;
    if (isTauriDesktop()) {
      const windowHandle = getCurrentWindow() as ReturnType<typeof getCurrentWindow> & {
        onMoved?: (handler: () => void) => Promise<() => void>;
      };
      if (typeof windowHandle.onMoved === "function") {
        void windowHandle
          .onMoved(() => {
            if (disposed) return;
            // Moving the window changes downward headroom to the screen bottom.
            reachedBottomRef.current = false;
            lastAutoHeightRef.current = null;
          })
          .then((remove) => {
            if (disposed) remove();
            else unlistenMoved = remove;
          })
          .catch(() => undefined);
      }
    }
    return () => {
      disposed = true;
      window.removeEventListener("window-manual-resize", onManualResize);
      unlistenMoved?.();
    };
  }, []);

  useEffect(() => {
    const content = contentRef.current;
    if (!content) return;
    const onWheel = (event: WheelEvent) => {
      if (event.deltaY < 0) {
        userScrollPausedRef.current = true;
      }
    };
    const onScroll = () => {
      const now = performance.now();
      const maxScrollTop = Math.max(0, content.scrollHeight - content.clientHeight);
      if (maxScrollTop <= 1) {
        userScrollPausedRef.current = false;
        return;
      }
      if (
        now <= programmaticScrollUntilRef.current &&
        Math.abs(content.scrollTop - lastProgrammaticScrollTopRef.current) <= 4
      ) {
        return;
      }
      if (content.scrollTop < lastProgrammaticScrollTopRef.current - 4) {
        userScrollPausedRef.current = true;
      } else if (maxScrollTop - content.scrollTop <= 24) {
        userScrollPausedRef.current = false;
      }
    };
    content.addEventListener("wheel", onWheel, { passive: true });
    content.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      content.removeEventListener("wheel", onWheel);
      content.removeEventListener("scroll", onScroll);
    };
  }, [contentRef]);

  useEffect(() => {
    if (!isTauriDesktop() || !quickTranslateVisible || manualResizedRef.current) return;
    void nativeInvoke<HeightFitResult>("fit_translation_window_height", {
      desiredLogicalHeight: QUICK_TRANSLATE_COMFORT_HEIGHT_PX,
      allowShrink: false,
    }).catch(() => undefined);
  }, [quickTranslateVisible]);

  const resultViewActive = isTauriDesktop() && !quickTranslateVisible && screenshotPhase === "idle" && Boolean(result);

  useEffect(() => {
    if (!resultViewActive) {
      scheduleFitRef.current = null;
      return;
    }
    let disposed = false;
    let frameId: number | null = null;

    const followActiveStreamingScroll = () => {
      const {
        result: currentResult,
        isAnyVisuallyStreaming: streamingNow,
        visuallyStreamingKeys: streamingKeysNow,
        expandedProviderIds: expandedNow,
      } = liveStateRef.current;
      if (disposed || !streamingNow || userScrollPausedRef.current || !currentResult) return;
      const content = contentRef.current;
      if (!content) return;
      const maxScrollTop = content.scrollHeight - content.clientHeight;
      if (maxScrollTop <= 1) return;

      // Always follow only the primary (first) model during batch translation—just
      // like single-model mode—unless the user explicitly triggered a refresh or
      // direction switch on another card. Other models continue streaming below so
      // the user can scroll down to read them at their own pace.
      const orderedKeys = currentResult.results.map(translationResultKey);
      const targetKey =
        followCardKeyRef.current && orderedKeys.includes(followCardKeyRef.current)
          ? followCardKeyRef.current
          : orderedKeys[0];
      if (!targetKey || !expandedNow.includes(targetKey)) return;
      const isTargetStreaming =
        streamingKeysNow.includes(targetKey) ||
        currentResult.results.some((item) => translationResultKey(item) === targetKey && Boolean(item.streaming));
      if (!isTargetStreaming) return;

      let targetScrollTop = maxScrollTop;
      const activeCard = cardElementsRef.current.get(targetKey);
      const isLastCard = orderedKeys[orderedKeys.length - 1] === targetKey;
      if (activeCard && !isLastCard) {
        const contentRect = content.getBoundingClientRect();
        const cardRect = activeCard.getBoundingClientRect();
        if (cardRect.height > 0 && contentRect.height > 0) {
          const cardBottomInContent = cardRect.bottom - contentRect.top + content.scrollTop;
          const desired = cardBottomInContent + 12 - content.clientHeight;
          targetScrollTop = Math.min(maxScrollTop, Math.max(0, desired));
        }
      }

      if (targetScrollTop > content.scrollTop + 1) {
        lastProgrammaticScrollTopRef.current = targetScrollTop;
        programmaticScrollUntilRef.current = performance.now() + 90;
        content.scrollTop = targetScrollTop;
      }
    };

    const dispatchFit = (desiredHeight: number, nextAllowShrink: boolean) => {
      if (disposed || manualResizedRef.current) return;
      if (
        !nextAllowShrink &&
        reachedBottomRef.current &&
        lastAutoHeightRef.current !== null &&
        desiredHeight >= lastAutoHeightRef.current
      ) {
        followActiveStreamingScroll();
        return;
      }
      if (
        lastAutoHeightRef.current !== null &&
        Math.abs(desiredHeight - lastAutoHeightRef.current) < 2 &&
        (!nextAllowShrink || desiredHeight >= lastAutoHeightRef.current)
      ) {
        followActiveStreamingScroll();
        return;
      }
      if (autoHeightInFlightRef.current) {
        const queued = queuedAutoHeightRef.current;
        queuedAutoHeightRef.current = {
          height: desiredHeight,
          allowShrink: Boolean(queued?.allowShrink || nextAllowShrink),
        };
        return;
      }
      autoHeightInFlightRef.current = true;
      lastAutoHeightRef.current = desiredHeight;
      void nativeInvoke<HeightFitResult>("fit_translation_window_height", {
        desiredLogicalHeight: desiredHeight,
        allowShrink: nextAllowShrink,
      })
        .then((fitResult) => {
          if (disposed || !fitResult) return;
          reachedBottomRef.current = Boolean(fitResult.reachedBottom);
          if (fitResult.reachedBottom) {
            followActiveStreamingScroll();
          }
        })
        .catch(() => undefined)
        .finally(() => {
          autoHeightInFlightRef.current = false;
          if (disposed || manualResizedRef.current) {
            queuedAutoHeightRef.current = null;
            return;
          }
          const pending = queuedAutoHeightRef.current;
          queuedAutoHeightRef.current = null;
          if (pending) dispatchFit(pending.height, pending.allowShrink);
        });
    };

    const measureAndFit = () => {
      frameId = null;
      if (disposed) return;
      followActiveStreamingScroll();
      if (manualResizedRef.current) return;
      const flowElement = resultFlowRef.current;
      if (!flowElement) return;
      const flowHeight = flowElement.getBoundingClientRect().height;
      if (flowHeight <= 0) return;
      const titlebarHeight = headerRef.current?.getBoundingClientRect().height || 40;
      const desiredHeight = Math.ceil(
        WINDOW_FRAME_AND_BORDER_VERTICAL_PX + titlebarHeight + flowHeight + WINDOW_HEIGHT_SAFETY_BUFFER_PX,
      );
      // Never shrink automatically during or after streaming; only shrink when the
      // user explicitly collapses source text or a provider card while idle.
      const allowShrink = !liveStateRef.current.isAnyVisuallyStreaming && pendingUserCollapseShrinkRef.current;
      if (allowShrink) {
        pendingUserCollapseShrinkRef.current = false;
      }
      dispatchFit(desiredHeight, allowShrink);
    };

    const scheduleFit = () => {
      if (disposed || frameId !== null) return;
      frameId = window.requestAnimationFrame(measureAndFit);
    };

    scheduleFitRef.current = scheduleFit;
    scheduleFit();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(scheduleFit);
    if (resultFlowRef.current) observer?.observe(resultFlowRef.current);

    return () => {
      disposed = true;
      scheduleFitRef.current = null;
      if (frameId !== null) window.cancelAnimationFrame(frameId);
      observer?.disconnect();
    };
  }, [resultViewActive, contentRef, headerRef, resultFlowRef]);

  useEffect(() => {
    if (!resultViewActive) return;
    scheduleFitRef.current?.();
  }, [
    resultViewActive,
    result,
    loading,
    isAnyVisuallyStreaming,
    visuallyStreamingKeys,
    collapseShrinkTick,
    expandedProviderIds,
    notice,
    sourceFontSize,
    translationFontSize,
  ]);

  return {
    handleVisualStreamingChange,
    requestUserCollapseShrink,
    resetForNewBatch,
    followCard,
    getCardRefCallback,
  };
}
