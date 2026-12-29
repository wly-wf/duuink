import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), focused: vi.fn(), handlers: [] as ((event: { payload: boolean }) => void)[] }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ label: "main" }) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onFocusChanged: (handler: (event: { payload: boolean }) => void) => { mocks.handlers.push(handler); return Promise.resolve(() => {}); },
    isFocused: mocks.focused, isMinimized: () => Promise.resolve(false),
    outerPosition: () => Promise.resolve({ x: 0, y: 0 }), outerSize: () => Promise.resolve({ width: 400, height: 300 }),
  }), cursorPosition: () => Promise.resolve({ x: 900, y: 900 }),
}));
import { MainWindow } from "../windows/MainWindow";

beforeEach(() => {
  vi.useFakeTimers();
  window.localStorage.clear();
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  mocks.handlers.length = 0;
  mocks.focused.mockReset();
  mocks.invoke.mockReset().mockImplementation((command: string, args?: Record<string, unknown>) => {
    if (command === "get_preferences") return Promise.resolve({ keepOnTop: false });
    if (command === "set_user_preference") return Promise.resolve({ keepOnTop: args?.value });
    if (command === "get_enabled_providers" || command === "get_provider_summaries") return Promise.resolve([]);
    return Promise.resolve(null);
  });
});
afterEach(() => { cleanup(); vi.useRealTimers(); });

async function startFocusQuery() {
  let resolve!: (focused: boolean) => void;
  mocks.focused.mockReturnValue(new Promise<boolean>((done) => { resolve = done; }));
  let view!: ReturnType<typeof render>;
  await act(async () => { view = render(<MainWindow />); });
  await act(async () => {
    mocks.handlers[mocks.handlers.length - 1]({ payload: false });
    await vi.advanceTimersByTimeAsync(250);
  });
  expect(mocks.focused).toHaveBeenCalledTimes(1);
  return { resolve, view };
}

it("ignores an old focus query after refocusing, even after the grace period", async () => {
  const { resolve } = await startFocusQuery();
  await act(async () => {
    mocks.handlers[mocks.handlers.length - 1]({ payload: true });
    await vi.advanceTimersByTimeAsync(401);
    resolve(false);
  });
  expect(mocks.invoke).not.toHaveBeenCalledWith("minimize_window", undefined);
});

it("ignores an old focus query after pinning", async () => {
  const { resolve } = await startFocusQuery();
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "置顶" })); });
  expect(screen.getByRole("button", { name: "取消置顶" })).toHaveAttribute("aria-pressed", "true");
  await act(async () => { resolve(false); });
  expect(mocks.invoke).not.toHaveBeenCalledWith("minimize_window", undefined);
});

it("ignores an old focus query after unmounting", async () => {
  const { resolve, view } = await startFocusQuery();
  view.unmount();
  await act(async () => { resolve(false); });
  expect(mocks.invoke).not.toHaveBeenCalledWith("minimize_window", undefined);
});

it("still minimizes an unpinned window that remains unfocused", async () => {
  const { resolve } = await startFocusQuery();
  await act(async () => { resolve(false); });
  expect(mocks.invoke).toHaveBeenCalledWith("minimize_window", undefined);
});
