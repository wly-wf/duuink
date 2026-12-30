import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: Record<string, unknown>) => mocks.invoke(command, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: (payload: { payload: unknown }) => void) => mocks.listen(event, handler),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "settings" }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
  }),
}));

Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });

import { SettingsWindow } from "../windows/SettingsWindow";

describe("SettingsWindow maximize control and responsive layout", () => {
  beforeEach(() => {
    delete document.documentElement.dataset.windowMaximized;
    mocks.invoke.mockReset().mockImplementation((command: string) => {
      if (command === "is_window_maximized") return Promise.resolve(false);
      if (command === "toggle_maximize_window") return Promise.resolve(true);
      if (command === "get_enabled_providers") return Promise.resolve([]);
      if (command === "get_custom_providers") return Promise.resolve([]);
      return Promise.resolve(undefined);
    });
    mocks.listen.mockReset().mockResolvedValue(() => {});
  });

  afterEach(() => {
    delete document.documentElement.dataset.windowMaximized;
    cleanup();
  });

  it("toggles maximize from the top-right button and syncs the document state", async () => {
    let maximized = false;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "is_window_maximized") return Promise.resolve(maximized);
      if (command === "toggle_maximize_window") {
        maximized = !maximized;
        return Promise.resolve(maximized);
      }
      if (command === "get_enabled_providers") return Promise.resolve([]);
      if (command === "get_custom_providers") return Promise.resolve([]);
      return Promise.resolve(undefined);
    });

    render(<SettingsWindow />);

    const maximizeButton = screen.getByRole("button", { name: "最大化" });
    expect(maximizeButton).toHaveAttribute("aria-pressed", "false");
    expect(document.documentElement.dataset.windowMaximized).toBeUndefined();

    fireEvent.click(maximizeButton);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "还原窗口" })).toHaveAttribute("aria-pressed", "true");
    });
    expect(mocks.invoke).toHaveBeenCalledWith("toggle_maximize_window", undefined);
    expect(document.documentElement.dataset.windowMaximized).toBe("true");

    fireEvent.click(screen.getByRole("button", { name: "还原窗口" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "最大化" })).toHaveAttribute("aria-pressed", "false");
    });
    expect(document.documentElement.dataset.windowMaximized).toBeUndefined();
  });

  it("toggles maximize on topbar double-click and follows native window-maximized-changed events", async () => {
    const { container } = render(<SettingsWindow />);
    await waitFor(() => {
      expect(mocks.listen).toHaveBeenCalledWith("window-maximized-changed", expect.any(Function));
    });

    const topbar = container.querySelector<HTMLElement>(".settings-topbar")!;
    fireEvent.doubleClick(topbar);
    await waitFor(() => {
      expect(mocks.invoke).toHaveBeenCalledWith("toggle_maximize_window", undefined);
    });

    const callsBeforeButtonDblClick = mocks.invoke.mock.calls.filter(([cmd]) => cmd === "toggle_maximize_window").length;
    fireEvent.doubleClick(screen.getByRole("button", { name: "最小化" }));
    expect(mocks.invoke.mock.calls.filter(([cmd]) => cmd === "toggle_maximize_window")).toHaveLength(callsBeforeButtonDblClick);

    const maximizedHandler = mocks.listen.mock.calls.find(([event]) => event === "window-maximized-changed")?.[1];
    expect(maximizedHandler).toBeTypeOf("function");

    act(() => maximizedHandler({ payload: false }));
    expect(screen.getByRole("button", { name: "最大化" })).toHaveAttribute("aria-pressed", "false");
    expect(document.documentElement.dataset.windowMaximized).toBeUndefined();

    act(() => maximizedHandler({ payload: true }));
    expect(screen.getByRole("button", { name: "还原窗口" })).toHaveAttribute("aria-pressed", "true");
    expect(document.documentElement.dataset.windowMaximized).toBe("true");
  });

  it("marks the settings content shell as a responsive container across pages", () => {
    const { container } = render(<SettingsWindow />);
    expect(container.querySelector(".settings-main")).toHaveClass("@container");
    expect(container.querySelector(".preferences-settings-page")).toHaveClass("max-w-[960px]");

    fireEvent.click(screen.getByRole("button", { name: "供应商" }));
    expect(container.querySelector(".provider-detail-page")).toHaveClass("@container");
  });
});
