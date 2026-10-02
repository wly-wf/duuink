import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ShortcutSettings } from "./ShortcutSettings";
const invoke = vi.hoisted(() => vi.fn());
const listen = vi.hoisted(() => vi.fn().mockResolvedValue(() => {}));
vi.mock("./useUserPreferences", () => ({ nativeInvoke: invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen }));
beforeEach(() => { invoke.mockReset().mockResolvedValue(null); listen.mockClear(); });
afterEach(cleanup);

it("records a new shortcut, cancels with Escape, and restores Alt+T", async () => {
  const { rerender } = render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置划词翻译快捷键" });
  expect(button).toHaveTextContent("Alt+T");
  expect(screen.getByRole("button", { name: "恢复默认" })).toBeDisabled();
  fireEvent.click(button);
  fireEvent.keyDown(button, { key: "Control", ctrlKey: true });
  expect(invoke).not.toHaveBeenCalledWith("set_user_preference", expect.anything());
  fireEvent.keyDown(button, { key: "q", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "selectionShortcut", value: "Ctrl+Shift+Q" }));
  await waitFor(() => expect(button).not.toBeDisabled());
  rerender(<ShortcutSettings shortcut="Ctrl+Shift+Q" />);
  fireEvent.click(button);
  fireEvent.keyDown(button, { key: "Escape" });
  expect(button).toHaveTextContent("Ctrl+Shift+Q");
  expect(invoke.mock.calls.filter(([command]) => command === "set_user_preference")).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "恢复默认" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "selectionShortcut", value: "Alt+T" }));
});

it("reports registration conflicts and retains the previous shortcut", async () => {
  invoke.mockImplementation((command) => command === "set_user_preference" ? Promise.reject("快捷键已被占用") : Promise.resolve(null));
  render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置划词翻译快捷键" });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_shortcut_error"));
  fireEvent.click(button);
  fireEvent.keyDown(button, { key: "q", ctrlKey: true });
  expect(await screen.findByRole("alert")).toHaveTextContent("快捷键已被占用");
  expect(button).toHaveTextContent("Alt+T");
  expect(button).not.toBeDisabled();
});

it("rejects incomplete and reserved combinations and shows startup errors", async () => {
  invoke.mockResolvedValue("Alt+T 注册失败");
  render(<ShortcutSettings shortcut="Alt+T" />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Alt+T 注册失败");
  const button = screen.getByRole("button", { name: "设置划词翻译快捷键" });
  fireEvent.click(button);
  for (const key of ["t", "F12"]) {
    fireEvent.keyDown(button, { key, altKey: key === "F12" });
    expect(screen.getByRole("alert")).toHaveTextContent("请使用 Ctrl 或 Alt");
  }
  expect(invoke).not.toHaveBeenCalledWith("set_user_preference", expect.anything());
  fireEvent.keyDown(button, { key: "Tab" });
  expect(button).toHaveTextContent("Alt+T");
});

it("can record the current global shortcut consumed by Windows", async () => {
  render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置划词翻译快捷键" });
  fireEvent.click(button);
  await waitFor(() => expect(listen).toHaveBeenCalledWith("selection-shortcut-recorded", expect.any(Function)));
  const handler = listen.mock.calls[0][1];
  await act(async () => handler({ payload: "Alt+T" }));
  expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "selectionShortcut", value: "Alt+T" });
});
