import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ShortcutSettings } from "../components/ShortcutSettings";
const invoke = vi.hoisted(() => vi.fn());
const listen = vi.hoisted(() => vi.fn().mockResolvedValue(() => {}));
vi.mock("../hooks/useUserPreferences", () => ({ nativeInvoke: invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen }));
beforeEach(() => { invoke.mockReset().mockResolvedValue(null); listen.mockClear(); });
afterEach(cleanup);

it("keeps shortcut text stable while restoring the default asynchronously", async () => {
  let complete!: () => void;
  const pending = new Promise<void>((resolve) => { complete = resolve; });
  invoke.mockImplementation((command) => command === "set_user_preference" ? pending : Promise.resolve(null));
  const { rerender } = render(<ShortcutSettings shortcut="Alt+Q" />);
  const button = screen.getByRole("button", { name: "设置划词翻译快捷键" });
  const reset = screen.getByRole("button", { name: "恢复默认" });
  fireEvent.click(reset);
  expect(button).toBeDisabled();
  expect(reset).toBeDisabled();
  expect(button).toHaveTextContent("Alt+Q");
  expect(screen.queryByText("保存中…")).not.toBeInTheDocument();
  // Native preferences may arrive before the save command completes.
  rerender(<ShortcutSettings shortcut="Alt+T" />);
  expect(button).toHaveTextContent("Alt+T");
  await act(async () => complete());
  expect(button).toHaveTextContent("Alt+T");
  expect(button).not.toBeDisabled();
});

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
  invoke.mockImplementation((_command, args) => Promise.resolve(args?.action ? null : "Alt+T 注册失败"));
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
  await waitFor(() => expect(listen).toHaveBeenCalledWith("shortcut-recorded", expect.any(Function)));
  const handler = listen.mock.calls[0][1];
  await act(async () => handler({ payload: "Alt+T" }));
  expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "selectionShortcut", value: "Alt+T" });
});

it("ignores duplicate native key events while a save is pending", async () => {
  let complete!: () => void;
  const pending = new Promise<void>((resolve) => { complete = resolve; });
  invoke.mockImplementation((command) => command === "set_user_preference" ? pending : Promise.resolve(null));
  render(<ShortcutSettings shortcut="Alt+T" />);
  fireEvent.click(screen.getByRole("button", { name: "设置划词翻译快捷键" }));
  await waitFor(() => expect(listen).toHaveBeenCalled());
  const handler = listen.mock.calls[0][1];
  act(() => { handler({ payload: "Alt+T" }); handler({ payload: "Alt+T" }); });
  expect(invoke.mock.calls.filter(([command]) => command === "set_user_preference")).toHaveLength(1);
  await act(async () => complete());
});

it("does not overwrite a new save error with a delayed startup status", async () => {
  let complete!: (value: string) => void;
  const startup = new Promise<string>((resolve) => { complete = resolve; });
  invoke.mockImplementation((command, args) => command === "get_shortcut_error"
    ? args?.action ? Promise.resolve(null) : startup : Promise.reject("新的快捷键已被占用"));
  render(<ShortcutSettings shortcut="Alt+Q" />);
  fireEvent.click(screen.getByRole("button", { name: "恢复默认" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("新的快捷键已被占用");
  await act(async () => complete("旧的启动错误"));
  expect(screen.getByRole("alert")).toHaveTextContent("新的快捷键已被占用");
});

it("configures screenshot translation independently and restores Alt+O", async () => {
  const { rerender } = render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置截图翻译快捷键" });
  const reset = screen.getByRole("button", { name: "恢复截图翻译默认快捷键" });
  expect(button).toHaveTextContent("Alt+O");
  expect(reset).toBeDisabled();
  fireEvent.click(button);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_shortcut_recording", { recording: true }));
  fireEvent.keyDown(button, { key: "s", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "screenshotShortcut", value: "Ctrl+Shift+S" }));
  await waitFor(() => expect(button).not.toBeDisabled());
  expect(invoke).toHaveBeenCalledWith("set_shortcut_recording", { recording: false });
  rerender(<ShortcutSettings shortcut="Alt+T" screenshotShortcut="Ctrl+Shift+S" />);
  fireEvent.click(reset);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "screenshotShortcut", value: "Alt+O" }));
  expect(screen.getByRole("button", { name: "设置划词翻译快捷键" })).toHaveTextContent("Alt+T");
});

it("configures quick translation independently and restores Alt+Q", async () => {
  const { rerender } = render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置快速翻译快捷键" });
  const reset = screen.getByRole("button", { name: "恢复快速翻译默认快捷键" });
  expect(button).toHaveTextContent("Alt+Q");
  expect(reset).toBeDisabled();
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_shortcut_error", { action: "quicktranslate" }));
  fireEvent.click(button);
  fireEvent.keyDown(button, { key: "q", ctrlKey: true });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "quickTranslateShortcut", value: "Ctrl+Q" }));
  await waitFor(() => expect(button).not.toBeDisabled());
  rerender(<ShortcutSettings shortcut="Alt+T" quickTranslateShortcut="Ctrl+Q" />);
  fireEvent.click(reset);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "quickTranslateShortcut", value: "Alt+Q" }));
  expect(screen.getByRole("button", { name: "设置划词翻译快捷键" })).toHaveTextContent("Alt+T");
  expect(screen.getByRole("button", { name: "设置截图翻译快捷键" })).toHaveTextContent("Alt+O");
});

it("records the registered screenshot hotkey and stops native recording on blur", async () => {
  render(<ShortcutSettings shortcut="Alt+T" />);
  const button = screen.getByRole("button", { name: "设置截图翻译快捷键" });
  fireEvent.click(button);
  await waitFor(() => expect(listen).toHaveBeenCalledWith("shortcut-recorded", expect.any(Function)));
  const handler = listen.mock.calls[0][1];
  await act(async () => handler({ payload: "Alt+O" }));
  expect(invoke).toHaveBeenCalledWith("set_user_preference", { preference: "screenshotShortcut", value: "Alt+O" });
  await waitFor(() => expect(button).not.toBeDisabled());
  fireEvent.click(button);
  fireEvent.blur(window);
  await waitFor(() => expect(button).toHaveTextContent("Alt+O"));
  expect(invoke).toHaveBeenCalledWith("set_shortcut_recording", { recording: false });
});

it("shows a screenshot registration conflict without changing the selection shortcut", async () => {
  invoke.mockImplementation((command, args) => {
    if (command === "get_shortcut_error" && args?.action === "screenshot") return Promise.resolve("Alt+O 注册失败");
    if (command === "set_user_preference") return Promise.reject("截图翻译与划词翻译不能使用相同的快捷键。");
    return Promise.resolve(null);
  });
  render(<ShortcutSettings shortcut="Alt+T" />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Alt+O 注册失败");
  const button = screen.getByRole("button", { name: "设置截图翻译快捷键" });
  fireEvent.click(button);
  fireEvent.keyDown(button, { key: "t", altKey: true });
  expect(await screen.findByRole("alert")).toHaveTextContent("不能使用相同的快捷键");
  expect(button).toHaveTextContent("Alt+O");
  expect(screen.getByRole("button", { name: "设置划词翻译快捷键" })).toHaveTextContent("Alt+T");
});
