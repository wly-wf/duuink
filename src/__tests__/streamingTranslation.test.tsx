import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyTranslationStreamUpdate, mergeTranslationSnapshot } from "../lib/translationSnapshots";
import type { Translation } from "../lib/providerCatalog";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, callback: (event: { payload: unknown }) => void) => {
    mocks.listeners.set(name, callback);
    return Promise.resolve(() => mocks.listeners.delete(name));
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ onFocusChanged: vi.fn().mockResolvedValue(() => {}) }),
  cursorPosition: vi.fn(),
}));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "main" }),
}));

import { MainWindow } from "../windows/MainWindow";

function emit(name: string, payload: unknown) {
  act(() => mocks.listeners.get(name)!({ payload }));
}

function baseInvoke(command: string) {
  if (command === "get_preferences") return Promise.resolve({ translationDirection: "auto" });
  if (command === "get_enabled_providers") return Promise.resolve(["deepseek"]);
  if (command === "get_provider_summaries") {
    return Promise.resolve([
      { providerId: "deepseek", vendorName: "DeepSeek", models: ["deepseek-chat"], error: null },
    ]);
  }
  return Promise.resolve(undefined);
}

describe("streaming translation snapshots", () => {
  it("applies ordered stream updates, supports repair resets, and ignores stale chunks", () => {
    const initial: Translation = {
      requestId: 10,
      source: "Hello world",
      targetLanguage: "zh",
      results: [
        {
          providerId: "deepseek",
          model: "deepseek-chat",
          targetLanguage: "zh",
          revision: 0,
          translation: null,
          error: null,
          streaming: true,
          streamSeq: 0,
        },
      ],
    };

    const step1 = applyTranslationStreamUpdate(initial, {
      requestId: 10,
      providerId: "deepseek",
      model: "deepseek-chat",
      revision: 0,
      streamSeq: 1,
      translation: "你好",
    });
    expect(step1?.results[0]).toMatchObject({ translation: "你好", streaming: true, streamSeq: 1 });

    // Stale/duplicate sequence is ignored.
    const stale = applyTranslationStreamUpdate(step1, {
      requestId: 10,
      providerId: "deepseek",
      model: "deepseek-chat",
      revision: 0,
      streamSeq: 1,
      translation: "你",
    });
    expect(stale).toBe(step1);

    // Repair reset clears text while keeping streaming active.
    const reset = applyTranslationStreamUpdate(step1, {
      requestId: 10,
      providerId: "deepseek",
      model: "deepseek-chat",
      revision: 0,
      streamSeq: 2,
      translation: null,
    });
    expect(reset?.results[0]).toMatchObject({ translation: null, streaming: true, streamSeq: 2 });

    // Final snapshot completes the row; subsequent late stream updates are ignored.
    const completed = mergeTranslationSnapshot(reset, {
      ...initial,
      results: [
        {
          ...initial.results[0],
          translation: "你好，世界",
          streaming: false,
          streamSeq: 3,
        },
      ],
    });
    expect(completed.results[0]).toMatchObject({ translation: "你好，世界", streaming: false, streamSeq: 3 });

    const lateAfterComplete = applyTranslationStreamUpdate(completed, {
      requestId: 10,
      providerId: "deepseek",
      model: "deepseek-chat",
      revision: 0,
      streamSeq: 99,
      translation: "过期流",
    });
    expect(lateAfterComplete).toBe(completed);
  });
});

describe("MainWindow streaming translation UI", () => {
  beforeEach(() => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
    mocks.invoke.mockReset().mockImplementation(baseInvoke);
    mocks.listeners.clear();
    window.localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("streams text incrementally without remounting, locks copy/refresh until reveal finishes, and shows caret", async () => {
    const { container } = render(<MainWindow />);
    await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

    vi.useFakeTimers();
    try {
      emit("translation-started", {
        requestId: 20,
        source: "Hello world",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
        ],
      });

      expect(screen.getByRole("status")).toHaveTextContent("翻译中…");
      expect(screen.queryByRole("button", { name: /复制.*译文/ })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "重新翻译 DeepSeek 的 deepseek-chat" })).toBeDisabled();

      const fullStreamText = "你好，世界，欢迎使用";
      emit("translation-stream", {
        requestId: 20,
        providerId: "deepseek",
        model: "deepseek-chat",
        revision: 0,
        streamSeq: 1,
        translation: fullStreamText,
      });

      const revealNode = container.querySelector(".translation-reveal");
      expect(revealNode).toBeInTheDocument();
      expect(revealNode).toHaveClass("is-streaming");
      expect(container.querySelector(".translation:not(.text-measure) .streaming-caret")).toBeInTheDocument();
      expect(container.querySelector(".translation.text-measure .streaming-caret")).not.toBeInTheDocument();
      const visibleText = () => container.querySelector(".translation:not(.text-measure)")?.textContent ?? "";
      expect(visibleText()).toBe("你");
      expect(visibleText().length).toBeLessThan(fullStreamText.length);
      expect(container.querySelector(".provider-body")).toHaveAttribute("aria-busy", "true");
      // Copy remains hidden and refresh remains disabled while streaming.
      expect(screen.queryByRole("button", { name: /复制.*译文/ })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "重新翻译 DeepSeek 的 deepseek-chat" })).toBeDisabled();
      // Direction switch stays enabled during streaming.
      expect(screen.getByRole("button", { name: /切换为英文/ })).toBeEnabled();

      // Text grows progressively without remounting the reveal container.
      const beforeAdvance = visibleText();
      act(() => {
        vi.advanceTimersByTime(160);
      });
      const afterAdvance = visibleText();
      expect(container.querySelector(".translation-reveal")).toBe(revealNode);
      expect(afterAdvance.length).toBeGreaterThan(beforeAdvance.length);
      expect(afterAdvance.length).toBeLessThan(fullStreamText.length);
      expect(fullStreamText.startsWith(afterAdvance)).toBe(true);

      // Final snapshot arrives before the paced reveal finishes; keep caret/locks active.
      const finalText = "你好，世界，欢迎使用！";
      emit("translation-result", {
        requestId: 20,
        source: "Hello world",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: finalText,
            error: null,
            streaming: false,
            streamSeq: 2,
          },
        ],
      });

      expect(container.querySelector(".translation-reveal")).toBe(revealNode);
      expect(revealNode).toHaveClass("is-streaming");
      expect(container.querySelector(".streaming-caret")).toBeInTheDocument();
      expect(container.querySelector(".provider-body")).toHaveAttribute("aria-busy", "true");
      expect(screen.queryByRole("button", { name: /复制.*译文/ })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "重新翻译 DeepSeek 的 deepseek-chat" })).toBeDisabled();

      act(() => {
        vi.advanceTimersByTime(1000);
      });

      expect(container.querySelector(".translation-reveal")).toBe(revealNode);
      expect(visibleText()).toBe(finalText);
      expect(revealNode).not.toHaveClass("is-streaming");
      expect(container.querySelector(".streaming-caret")).not.toBeInTheDocument();
      expect(container.querySelector(".provider-body")).toHaveAttribute("aria-busy", "false");
      expect(screen.getByRole("button", { name: "复制 DeepSeek 的 deepseek-chat 译文" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "重新翻译 DeepSeek 的 deepseek-chat" })).toBeEnabled();
    } finally {
      vi.useRealTimers();
    }
  });

  it("handles mid-stream repair reset and keeps expanded state across streamed chunks", async () => {
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const height = this.classList.contains("text-measure") ? 240 : 120;
      return {
        x: 0,
        y: 0,
        width: 400,
        height,
        top: 0,
        right: 400,
        bottom: height,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect;
    });

    try {
      const { container } = render(<MainWindow />);
      await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

      vi.useFakeTimers();
      try {
        emit("translation-started", {
          requestId: 21,
          source: "测试文本",
          targetLanguage: "en",
          results: [
            {
              providerId: "deepseek",
              model: "deepseek-chat",
              targetLanguage: "en",
              revision: 0,
              translation: null,
              error: null,
              streaming: true,
              streamSeq: 0,
            },
          ],
        });

        emit("translation-stream", {
          requestId: 21,
          providerId: "deepseek",
          model: "deepseek-chat",
          revision: 0,
          streamSeq: 1,
          translation: "First chunk of a long streamed translation",
        });

        act(() => {
          vi.advanceTimersByTime(32);
        });

        const expandButton = screen.getByRole("button", { name: "展开完整译文" });
        fireEvent.click(expandButton);
        expect(screen.getByRole("button", { name: "收起完整译文" })).toHaveAttribute("aria-expanded", "true");

        // Next streamed token must NOT collapse the expanded translation.
        emit("translation-stream", {
          requestId: 21,
          providerId: "deepseek",
          model: "deepseek-chat",
          revision: 0,
          streamSeq: 2,
          translation: "First chunk of a long streamed translation with more words",
        });
        act(() => {
          vi.advanceTimersByTime(200);
        });
        expect(screen.getByRole("button", { name: "收起完整译文" })).toHaveAttribute("aria-expanded", "true");

        // Repair reset clears text back to pending indicator before streaming corrected text.
        emit("translation-stream", {
          requestId: 21,
          providerId: "deepseek",
          model: "deepseek-chat",
          revision: 0,
          streamSeq: 3,
          translation: null,
        });
        expect(screen.getByRole("status")).toHaveTextContent("翻译中…");

        emit("translation-stream", {
          requestId: 21,
          providerId: "deepseek",
          model: "deepseek-chat",
          revision: 0,
          streamSeq: 4,
          translation: "Repaired English translation",
        });
        act(() => {
          vi.advanceTimersByTime(1500);
        });
        expect(container.querySelector(".translation:not(.text-measure)")).toHaveTextContent("Repaired English translation");
      } finally {
        vi.useRealTimers();
      }
    } finally {
      rectSpy.mockRestore();
    }
  });

  it("renders pre-completed snapshots immediately without caret and respects prefers-reduced-motion", async () => {
    const { container } = render(<MainWindow />);
    await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

    emit("translation-result", {
      requestId: 30,
      source: "Hello",
      targetLanguage: "zh",
      results: [
        {
          providerId: "deepseek",
          model: "deepseek-chat",
          targetLanguage: "zh",
          revision: 0,
          translation: "你好，这是已完成的历史结果",
          error: null,
          streaming: false,
          streamSeq: 1,
        },
      ],
    });

    expect(container.querySelector(".translation:not(.text-measure)")).toHaveTextContent("你好，这是已完成的历史结果");
    expect(container.querySelector(".streaming-caret")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "复制 DeepSeek 的 deepseek-chat 译文" })).toBeInTheDocument();

    const originalMatchMedia = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: query === "(prefers-reduced-motion: reduce)",
        media: query,
        onchange: null,
        addListener: vi.fn(),
        removeListener: vi.fn(),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    });
    try {
      emit("translation-started", {
        requestId: 31,
        source: "Hello",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
        ],
      });

      emit("translation-stream", {
        requestId: 31,
        providerId: "deepseek",
        model: "deepseek-chat",
        revision: 0,
        streamSeq: 1,
        translation: "减弱动态效果时直接显示完整文本",
      });

      expect(container.querySelector(".translation:not(.text-measure)")).toHaveTextContent(
        "减弱动态效果时直接显示完整文本",
      );
    } finally {
      Object.defineProperty(window, "matchMedia", {
        configurable: true,
        value: originalMatchMedia,
      });
    }
  });

  it("extends window height downward during streaming and pauses after manual user resize", async () => {
    let flowHeight = 260;
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const height = this.classList.contains("translation-result-flow")
        ? flowHeight
        : this.classList.contains("titlebar")
          ? 40
          : 0;
      return {
        x: 0,
        y: 0,
        width: 440,
        height,
        top: 0,
        right: 440,
        bottom: height,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect;
    });

    try {
      render(<MainWindow />);
      await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

      emit("translation-started", {
        requestId: 40,
        source: "A long streaming paragraph",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
        ],
      });

      await waitFor(() => {
        expect(mocks.invoke).toHaveBeenCalledWith("fit_translation_window_height", {
          desiredLogicalHeight: 324,
          allowShrink: false,
        });
      });

      flowHeight = 440;
      emit("translation-stream", {
        requestId: 40,
        providerId: "deepseek",
        model: "deepseek-chat",
        revision: 0,
        streamSeq: 1,
        translation: "第一段流式译文不断往下增长直到填满屏幕底部。",
      });

      await waitFor(() => {
        expect(mocks.invoke).toHaveBeenCalledWith("fit_translation_window_height", {
          desiredLogicalHeight: 504,
          allowShrink: false,
        });
      });

      // Manual resize pauses auto-fit for the active translation batch.
      const callsBeforeManual = mocks.invoke.mock.calls.filter(([cmd]) => cmd === "fit_translation_window_height").length;
      window.dispatchEvent(new Event("window-manual-resize"));
      flowHeight = 560;
      emit("translation-stream", {
        requestId: 40,
        providerId: "deepseek",
        model: "deepseek-chat",
        revision: 0,
        streamSeq: 2,
        translation: "用户手动拖拽调整高度后，不再抢占窗口高度。",
      });
      await new Promise((resolve) => window.requestAnimationFrame(() => resolve(undefined)));
      const callsAfterManual = mocks.invoke.mock.calls.filter(([cmd]) => cmd === "fit_translation_window_height").length;
      expect(callsAfterManual).toBe(callsBeforeManual);
    } finally {
      rectSpy.mockRestore();
    }
  });

  it("never shrinks mid-reveal when network streaming finishes early and auto-scrolls at screen bottom until user wheels up", async () => {
    let flowHeight = 320;
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const height = this.classList.contains("translation-result-flow")
        ? flowHeight
        : this.classList.contains("titlebar")
          ? 40
          : this.classList.contains("content")
            ? 400
            : this.classList.contains("provider-card")
              ? 380
              : 0;
      return {
        x: 0,
        y: 0,
        width: 440,
        height,
        top: 0,
        right: 440,
        bottom: height,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect;
    });

    mocks.invoke.mockImplementation((command: string) => {
      if (command === "get_enabled_providers") return Promise.resolve(["deepseek"]);
      if (command === "get_provider_summaries") {
        return Promise.resolve([
          { providerId: "deepseek", vendorName: "DeepSeek", models: ["deepseek-chat"], error: null },
        ]);
      }
      if (command === "fit_translation_window_height") {
        return Promise.resolve({ resized: false, reachedBottom: true, targetOuterHeight: 460 });
      }
      return Promise.resolve(undefined);
    });

    try {
      const { container } = render(<MainWindow />);
      await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

      const contentEl = container.querySelector<HTMLElement>(".content")!;
      let currentScrollHeight = 620;
      Object.defineProperty(contentEl, "clientHeight", { configurable: true, get: () => 400 });
      Object.defineProperty(contentEl, "scrollHeight", { configurable: true, get: () => currentScrollHeight });

      emit("translation-started", {
        requestId: 41,
        source: "A long source paragraph",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
        ],
      });

      // Backend finishes early with a long translation while smoothed reveal is still typing out.
      flowHeight = 460;
      emit("translation-result", {
        requestId: 41,
        source: "A long source paragraph",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: "这是一段较长的流式译文，用来验证网络提前完成后窗口绝不突兀缩短，并在触底后自动滚动显示最新内容。".repeat(4),
            error: null,
            streaming: false,
            streamSeq: 2,
          },
        ],
      });

      await waitFor(() => {
        expect(contentEl.scrollTop).toBe(220);
      });

      // Every height-fit call during streaming/reveal must keep allowShrink: false.
      const heightCalls = mocks.invoke.mock.calls.filter(([cmd]) => cmd === "fit_translation_window_height");
      expect(heightCalls.length).toBeGreaterThan(0);
      for (const [, args] of heightCalls) {
        expect((args as { allowShrink: boolean }).allowShrink).toBe(false);
      }

      // User scrolls up with mouse wheel -> auto-scroll immediately yields control.
      fireEvent.wheel(contentEl, { deltaY: -120 });
      contentEl.scrollTop = 40;
      currentScrollHeight = 760;
      flowHeight = 600;
      emit("translation-stream", {
        requestId: 41,
        providerId: "deepseek",
        model: "deepseek-chat",
        revision: 0,
        streamSeq: 3,
        translation: "更多追加内容",
      });
      await new Promise((resolve) => window.requestAnimationFrame(() => resolve(undefined)));
      expect(contentEl.scrollTop).toBe(40);
    } finally {
      rectSpy.mockRestore();
    }
  });

  it("tracks only the first model during multi-model concurrent streaming without jumping to the second model", async () => {
    let firstCardBottom = 520;
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains("translation-result-flow")) {
        return { x: 0, y: 0, width: 440, height: 920, top: 0, right: 440, bottom: 920, left: 0, toJSON: () => ({}) } as DOMRect;
      }
      if (this.classList.contains("titlebar")) {
        return { x: 0, y: 0, width: 440, height: 40, top: 0, right: 440, bottom: 40, left: 0, toJSON: () => ({}) } as DOMRect;
      }
      if (this.classList.contains("content")) {
        return { x: 0, y: 40, width: 440, height: 400, top: 40, right: 440, bottom: 440, left: 0, toJSON: () => ({}) } as DOMRect;
      }
      if (this.classList.contains("provider-card")) {
        const scrollTop = document.querySelector<HTMLElement>(".content")?.scrollTop ?? 0;
        const cards = Array.from(document.querySelectorAll(".provider-card"));
        const isFirst = cards[0] === this;
        const top = (isFirst ? 120 : firstCardBottom + 10) - scrollTop;
        const bottom = (isFirst ? firstCardBottom : firstCardBottom + 410) - scrollTop;
        return { x: 0, y: top, width: 420, height: bottom - top, top, right: 420, bottom, left: 0, toJSON: () => ({}) } as DOMRect;
      }
      return { x: 0, y: 0, width: 0, height: 0, top: 0, right: 0, bottom: 0, left: 0, toJSON: () => ({}) } as DOMRect;
    });

    mocks.invoke.mockImplementation((command: string) => {
      if (command === "get_enabled_providers") return Promise.resolve(["deepseek", "xiaomi"]);
      if (command === "get_provider_summaries") {
        return Promise.resolve([
          { providerId: "deepseek", vendorName: "DeepSeek", models: ["deepseek-chat"], error: null },
          { providerId: "xiaomi", vendorName: "Xiaomi MiMo", models: ["mimo-v2.6-pro"], error: null },
        ]);
      }
      if (command === "fit_translation_window_height") {
        return Promise.resolve({ resized: false, reachedBottom: true, targetOuterHeight: 460 });
      }
      return Promise.resolve(undefined);
    });

    try {
      const { container } = render(<MainWindow />);
      await waitFor(() => expect(mocks.listeners.has("translation-stream")).toBe(true));

      const contentEl = container.querySelector<HTMLElement>(".content")!;
      Object.defineProperty(contentEl, "clientHeight", { configurable: true, get: () => 400 });
      Object.defineProperty(contentEl, "scrollHeight", { configurable: true, get: () => 920 });

      emit("translation-started", {
        requestId: 50,
        source: "Long multi-model source",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
          {
            providerId: "xiaomi",
            model: "mimo-v2.6-pro",
            targetLanguage: "zh",
            revision: 0,
            translation: null,
            error: null,
            streaming: true,
            streamSeq: 0,
          },
        ],
      });

      // Card 1 bottom at 520 relative to viewport top 40 -> cardBottomInContent = 480 -> targetScrollTop = 480 + 12 - 400 = 92.
      await waitFor(() => {
        expect(contentEl.scrollTop).toBe(92);
      });

      // Model 1 finishes while Model 2 continues streaming below: scroll must stay on Model 1 (not jump to 520).
      emit("translation-result", {
        requestId: 50,
        source: "Long multi-model source",
        targetLanguage: "zh",
        results: [
          {
            providerId: "deepseek",
            model: "deepseek-chat",
            targetLanguage: "zh",
            revision: 0,
            translation: "模型一完成",
            error: null,
            streaming: false,
            streamSeq: 2,
          },
          {
            providerId: "xiaomi",
            model: "mimo-v2.6-pro",
            targetLanguage: "zh",
            revision: 0,
            translation: "模型二仍在持续流式输出更多译文内容",
            error: null,
            streaming: true,
            streamSeq: 2,
          },
        ],
      });

      await new Promise((resolve) => window.requestAnimationFrame(() => resolve(undefined)));
      expect(contentEl.scrollTop).toBe(92);
    } finally {
      rectSpy.mockRestore();
    }
  });
});
