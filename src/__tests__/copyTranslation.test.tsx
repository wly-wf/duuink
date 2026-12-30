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
});
