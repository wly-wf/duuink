import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ label: "main" }) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onFocusChanged: () => Promise.resolve(() => {}),
    isFocused: () => Promise.resolve(true),
    isMinimized: () => Promise.resolve(false),
    outerPosition: () => Promise.resolve({ x: 0, y: 0 }),
    outerSize: () => Promise.resolve({ width: 480, height: 660 }),
  }),
  cursorPosition: () => Promise.resolve({ x: 100, y: 100 }),
}));

import { MainWindow } from "../windows/MainWindow";

describe("MainWindow copy translation action", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
    mocks.invoke.mockReset().mockResolvedValue(undefined);
  });

  it("copies a model translation to clipboard and shows copied feedback", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "get_enabled_providers") return Promise.resolve(["deepseek"]);
      if (command === "get_provider_summaries") {
        return Promise.resolve([
          { providerId: "deepseek", vendorName: "DeepSeek", models: ["deepseek-chat"], error: null },
        ]);
      }
      if (command === "get_latest_translation") {
        return Promise.resolve({
          requestId: 1,
          source: "Hello world",
          targetLanguage: "zh",
          results: [
            {
              providerId: "deepseek",
              model: "deepseek-chat",
              targetLanguage: "zh",
              translation: "你好，世界",
            },
          ],
        });
      }
      return Promise.resolve(undefined);
    });

    render(<MainWindow />);

    const copyButton = await screen.findByRole("button", { name: "复制 DeepSeek 的 deepseek-chat 译文" });
    fireEvent.click(copyButton);

    await waitFor(() => expect(writeText).toHaveBeenCalledWith("你好，世界"));
    await waitFor(() => expect(screen.getByRole("button", { name: "已复制译文" })).toBeInTheDocument());
  });

  it("renders a single top source section and places each model header above its translation card", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "get_enabled_providers") return Promise.resolve(["deepseek", "xiaomi"]);
      if (command === "get_provider_summaries") {
        return Promise.resolve([
          { providerId: "deepseek", vendorName: "DeepSeek", models: ["deepseek-chat"], error: null },
          { providerId: "xiaomi", vendorName: "Xiaomi MiMo", models: ["mimo-v2.5-pro"], error: null },
        ]);
      }
      if (command === "get_latest_translation") {
        return Promise.resolve({
          requestId: 2,
          source: "Hello world",
          targetLanguage: "zh",
          results: [
            { providerId: "deepseek", model: "deepseek-chat", targetLanguage: "zh", translation: "你好，世界" },
            { providerId: "xiaomi", model: "mimo-v2.5-pro", targetLanguage: "zh", translation: "世界你好" },
          ],
        });
      }
      return Promise.resolve(undefined);
    });

    const { container } = render(<MainWindow />);

    await screen.findByRole("button", { name: "复制 DeepSeek 的 deepseek-chat 译文" });

    // Titlebar shows only the app mark without app-name text; divider aligns to card width.
    expect(container.querySelector(".app-name")).toBeNull();
    expect(container.querySelector(".translation-divider")).toBeInTheDocument();

    // Source text is shown once at the top rather than duplicated per model.
    expect(container.querySelectorAll(".translation-source-section")).toHaveLength(1);
    expect(container.querySelectorAll(".source:not(.text-measure)")).toHaveLength(1);

    // Every model card places its model/vendor header above the translation body.
    const cards = Array.from(container.querySelectorAll<HTMLElement>(".provider-card"));
    expect(cards).toHaveLength(2);
    for (const card of cards) {
      const header = card.querySelector(".provider-card-header");
      const body = card.querySelector(".provider-body");
      expect(header).not.toBeNull();
      expect(body).not.toBeNull();
      expect(header!.compareDocumentPosition(body!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    }

    fireEvent.click(screen.getByRole("button", { name: "复制原文" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("Hello world"));
  });
});
