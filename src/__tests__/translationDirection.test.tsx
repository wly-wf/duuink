import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MainWindow } from "../windows/MainWindow";
import { SettingsWindow } from "../windows/SettingsWindow";
import type { Translation } from "../lib/providerCatalog";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((name: string, callback: (event: { payload: unknown }) => void) => {
  mocks.listeners.set(name, callback);
  return Promise.resolve(() => mocks.listeners.delete(name));
}) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ onFocusChanged: vi.fn().mockResolvedValue(() => {}) }), cursorPosition: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ label: "main" }) }));

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: string) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function batch(requestId: number, targetLanguage: "zh" | "en", translation: string | null = null): Translation {
  return { requestId, targetLanguage, source: "Please click 确定 to continue.", results: [
    { providerId: "deepseek", model: "model-a", targetLanguage, revision: 0, translation },
    { providerId: "qwen", model: "model-b", targetLanguage, revision: 0, translation },
  ] };
}

function switched(index: number, targetLanguage: "zh" | "en", revision = 1, translation: string | null = null): Translation {
  const snapshot = batch(1, "zh", "原有译文");
  snapshot.results[index] = { ...snapshot.results[index], targetLanguage, revision, translation };
  return snapshot;
}

function baseInvoke(command: string, args?: Record<string, unknown>) {
  if (command === "get_preferences") return Promise.resolve({ translationDirection: "auto" });
  if (command === "get_latest_translation") return Promise.resolve(batch(1, "zh"));
  if (command === "get_enabled_providers") return Promise.resolve(["deepseek", "qwen"]);
  if (command === "get_provider_summaries") return Promise.resolve([
    { providerId: "deepseek", vendorName: "DeepSeek", models: ["model-a"], error: null },
    { providerId: "qwen", vendorName: "Qwen", models: ["model-b"], error: null },
  ]);
  if (command === "set_user_preference") return Promise.resolve({ [String(args?.preference)]: args?.value });
  if (command === "get_custom_providers") return Promise.resolve([]);
  return Promise.resolve(undefined);
}

beforeEach(() => {
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  mocks.invoke.mockReset().mockImplementation(baseInvoke);
  mocks.listeners.clear();
  window.localStorage.clear();
});
afterEach(cleanup);

it("defaults OCR to WeChat and saves a switch to RapidOCR", async () => {
  render(<SettingsWindow />);
  const select = await screen.findByRole("combobox", { name: "默认 OCR" });
  expect(select).toHaveTextContent("微信 OCR");
  fireEvent.click(select);
  fireEvent.click(screen.getByRole("option", { name: "RapidOCR" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_user_preference", { preference: "defaultOcrEngine", value: "rapidocr" }));
  expect(select).toHaveTextContent("RapidOCR");
});

it("restores the saved OCR choice and rolls it back if saving fails", async () => {
  mocks.invoke.mockImplementation((command, args) => {
    if (command === "get_preferences") return Promise.resolve({ defaultOcrEngine: "rapidocr" });
    if (command === "set_user_preference") return Promise.reject("无法保存");
    return baseInvoke(command, args);
  });
  render(<SettingsWindow />);
  const select = await screen.findByRole("combobox", { name: "默认 OCR" });
  await waitFor(() => expect(select).toHaveTextContent("RapidOCR"));
  fireEvent.click(select);
  fireEvent.click(screen.getByRole("option", { name: "微信 OCR" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_user_preference", { preference: "defaultOcrEngine", value: "wechat" }));
  await waitFor(() => expect(select).toHaveTextContent("RapidOCR"));
});

function emit(name: string, payload: unknown) {
  act(() => mocks.listeners.get(name)!({ payload }));
}

it("switches only the selected model, rejects its late result, and keeps per-model typography", async () => {
  const changed = deferred<Translation>();
  mocks.invoke.mockImplementation((command, args) => command === "change_translation_target" ? changed.promise : baseInvoke(command, args));
  render(<MainWindow />);
  const english = (await screen.findAllByRole("button", { name: /切换为英文/ }))[0];
  const directionIcon = english.innerHTML;
  expect(english).toHaveAttribute("aria-label", expect.stringContaining("当前译为中文"));
  expect(english.parentElement).toHaveClass("provider-card-header");
  expect(english.nextElementSibling).toHaveClass("provider-refresh-button");
  // Source contains Chinese, but the resolved target is explicitly Chinese.
  fireEvent.click(english);
  expect(mocks.invoke).toHaveBeenCalledWith("change_translation_target", { requestId: 1, provider: "deepseek", model: "model-a", targetLanguage: "en" });
  expect(english).toBeDisabled();
  expect(screen.getAllByRole("button", { name: /切换为英文/ })[1]).toBeEnabled();
  emit("translation-started", switched(0, "en"));
  expect(english).toBeEnabled();
  expect(english.innerHTML).toBe(directionIcon);
  expect(english).toHaveAttribute("aria-label", expect.stringContaining("当前译为英文"));
  expect(screen.getAllByRole("button", { name: /切换为中文/ })).toHaveLength(1);
  expect(screen.getAllByRole("button", { name: /切换为英文/ })).toHaveLength(1);
  expect(screen.getByText("原有译文", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  emit("translation-result", batch(1, "zh", "过期译文"));
  expect(screen.queryByText("过期译文")).not.toBeInTheDocument();
  await act(async () => changed.resolve(switched(0, "en", 1, "Please click Confirm to continue.")));
  expect(document.querySelectorAll(".translation-english:not(.text-measure)")).toHaveLength(1);
  expect(document.querySelectorAll(".translation-chinese:not(.text-measure)")).toHaveLength(1);
  expect(mocks.invoke.mock.calls.some(([command]) => command === "set_user_preference")).toBe(false);
});

it("allows another switch during translation and ignores the superseded command failure", async () => {
  const first = deferred<Translation>();
  const second = deferred<Translation>();
  mocks.invoke.mockImplementation((command, args) => command === "change_translation_target"
    ? (args.targetLanguage === "en" ? first.promise : second.promise) : baseInvoke(command, args));
  render(<MainWindow />);
  fireEvent.click((await screen.findAllByRole("button", { name: /切换为英文/ }))[0]);
  emit("translation-started", switched(0, "en"));
  fireEvent.click(screen.getByRole("button", { name: /切换为中文/ }));
  expect(mocks.invoke).toHaveBeenCalledWith("change_translation_target", { requestId: 1, provider: "deepseek", model: "model-a", targetLanguage: "zh" });
  await act(async () => first.reject("旧请求失败"));
  expect(screen.queryByText("旧请求失败")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /切换为中文/ })).toBeDisabled();
  emit("translation-started", switched(0, "zh", 2));
  emit("translation-result", switched(0, "en", 1, "Obsolete"));
  expect(screen.queryByText("Obsolete")).not.toBeInTheDocument();
  await act(async () => second.resolve(switched(0, "zh", 2, "请点击确定以继续。")));
  expect(document.querySelectorAll(".translation-chinese:not(.text-measure)")).toHaveLength(2);
  expect(screen.getAllByRole("button", { name: /切换为英文/ })[0]).toHaveAttribute("aria-label", expect.stringContaining("当前译为中文"));
});

it("allows concurrent switches on different models and merges out-of-order replies", async () => {
  const first = deferred<Translation>();
  const second = deferred<Translation>();
  mocks.invoke.mockImplementation((command, args) => command === "change_translation_target"
    ? (args.provider === "deepseek" ? first.promise : second.promise) : baseInvoke(command, args));
  render(<MainWindow />);
  const buttons = await screen.findAllByRole("button", { name: /切换为英文/ });
  fireEvent.click(buttons[0]);
  fireEvent.click(buttons[1]);
  expect(mocks.invoke).toHaveBeenCalledWith("change_translation_target", { requestId: 1, provider: "qwen", model: "model-b", targetLanguage: "en" });
  const firstStarted = switched(0, "en");
  const secondStarted = switched(1, "en");
  secondStarted.results[0] = firstStarted.results[0];
  emit("translation-started", secondStarted);
  emit("translation-started", firstStarted);
  expect(screen.getAllByRole("button", { name: /切换为中文/ })).toHaveLength(2);
  await act(async () => second.resolve(switched(1, "en", 1, "Second model done")));
  await act(async () => first.resolve(switched(0, "en", 1, "First model done")));
  expect(screen.getByText("First model done", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  expect(screen.getByText("Second model done", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  expect(screen.getAllByRole("button", { name: /切换为中文/ })).toHaveLength(2);
});

it("refreshes a switched model without changing either model's direction", async () => {
  const refresh = deferred<Translation>();
  mocks.invoke.mockImplementation((command, args) => {
    if (command === "change_translation_target") return Promise.resolve(switched(0, "en", 1, "English result"));
    if (command === "retranslate_model") return refresh.promise;
    return baseInvoke(command, args);
  });
  render(<MainWindow />);
  fireEvent.click((await screen.findAllByRole("button", { name: /切换为英文/ }))[0]);
  await screen.findByText("English result", { selector: ".translation:not(.text-measure) p" });
  fireEvent.click(screen.getByRole("button", { name: "重新翻译 DeepSeek 的 model-a" }));
  expect(mocks.invoke).toHaveBeenCalledWith("retranslate_model", { requestId: 1, provider: "deepseek", model: "model-a" });
  emit("translation-started", switched(0, "en", 2));
  await act(async () => refresh.resolve(switched(0, "en", 2, "Refreshed English")));
  expect(screen.getByText("Refreshed English", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  expect(screen.getByText("原有译文", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /DeepSeek.*当前译为英文/ })).toBeEnabled();
  expect(screen.getByRole("button", { name: /Qwen.*当前译为中文/ })).toBeEnabled();
});

it("keeps the original direction on failure and permits retry", async () => {
  mocks.invoke.mockImplementation((command, args) => command === "change_translation_target"
    ? Promise.reject("原翻译使用的供应商已停用") : baseInvoke(command, args));
  render(<MainWindow />);
  fireEvent.click((await screen.findAllByRole("button", { name: /切换为英文/ }))[0]);
  expect(await screen.findByText("原翻译使用的供应商已停用")).toBeInTheDocument();
  expect(screen.getAllByRole("button", { name: /切换为英文/ })[0]).toHaveAttribute("aria-label", expect.stringContaining("当前译为中文"));
  expect(screen.getAllByRole("button", { name: /切换为英文/ })[0]).toBeEnabled();
});

it("does not carry a result override into the next manual translation", async () => {
  mocks.invoke.mockImplementation((command, args) => {
    if (command === "change_translation_target") return Promise.resolve(switched(0, "en", 1, "Confirmed"));
    if (command === "translate_text") return Promise.resolve({ ...batch(3, "zh", "新任务"), source: args.text });
    return baseInvoke(command, args);
  });
  render(<MainWindow />);
  fireEvent.click((await screen.findAllByRole("button", { name: /切换为英文/ }))[0]);
  await waitFor(() => expect(screen.getAllByRole("button", { name: /切换为中文/ })[0]).toHaveAttribute("aria-label", expect.stringContaining("当前译为英文")));
  fireEvent.click(screen.getByRole("button", { name: "快速翻译" }));
  fireEvent.change(screen.getByLabelText("输入文本"), { target: { value: "New task" } });
  fireEvent.click(screen.getByRole("button", { name: "翻译" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("translate_text", { text: "New task", provider: "deepseek", model: "model-a" }));
  expect((await screen.findAllByRole("button", { name: /切换为英文/ }))[0]).toHaveAttribute("aria-label", expect.stringContaining("当前译为中文"));
});

it("saves the new-task direction independently of the current result", async () => {
  render(<SettingsWindow />);
  const select = await screen.findByRole("combobox", { name: "新任务默认翻译方向" });
  expect(select).toHaveTextContent("智能中英互译");
  fireEvent.click(select);
  expect(screen.getByRole("option", { name: "智能中英互译" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("option", { name: "始终译成英文" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_user_preference", { preference: "translationDirection", value: "en" }));
  expect(mocks.invoke.mock.calls.some(([command]) => command === "change_translation_target")).toBe(false);
  expect(select).toHaveFocus();
  fireEvent.keyDown(select, { key: "ArrowDown" });
  fireEvent.keyDown(select, { key: "Home" });
  fireEvent.keyDown(select, { key: "Enter" });
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_user_preference", { preference: "translationDirection", value: "auto" }));
  expect(screen.queryByRole("listbox", { name: "新任务默认翻译方向" })).not.toBeInTheDocument();
});
