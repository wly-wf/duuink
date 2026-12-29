import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MainWindow } from "../windows/MainWindow";
import { OcrSettings } from "../components/OcrSettings";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), listeners: new Map<string, (event: { payload: unknown }) => void>() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((name: string, callback: (event: { payload: unknown }) => void) => {
  mocks.listeners.set(name, callback); return Promise.resolve(() => mocks.listeners.delete(name));
}) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ onFocusChanged: vi.fn().mockResolvedValue(() => {}) }), cursorPosition: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ label: "main" }) }));

beforeEach(() => {
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  window.localStorage.clear(); mocks.listeners.clear(); mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command) => {
    if (command === "get_preferences") return Promise.resolve({});
    if (command === "get_enabled_providers") return Promise.resolve(["deepseek"]);
    if (command === "get_provider_summaries") return Promise.resolve([{ providerId: "deepseek", vendorName: "DeepSeek", models: ["chat"], error: null }]);
    return Promise.resolve(null);
  });
});
afterEach(cleanup);
const emit = (name: string, payload: unknown) => act(() => mocks.listeners.get(name)!({ payload }));

it("does not show the previous result while capture, OCR, or new-batch preparation is in progress", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  const previous = { source: "Previous screenshot", requestId: 2, results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: "上次截图的译文" },
  ] };
  emit("translation-result", previous);
  expect(screen.getAllByText("上次截图的译文").length).toBeGreaterThan(0);

  emit("screenshot-status", "selecting");
  // The native window is restored before OCR begins and before a new batch exists.
  expect(screen.queryAllByText("上次截图的译文")).toHaveLength(0);
  emit("translation-window:open", undefined);
  emit("screenshot-status", "recognizing");
  expect(screen.queryAllByText("上次截图的译文")).toHaveLength(0);
  emit("screenshot-status", "idle");
  // OCR's idle event precedes asynchronous provider setup / translation-started.
  expect(screen.queryAllByText("上次截图的译文")).toHaveLength(0);
  emit("translation-result", { ...previous, results: [{ ...previous.results[0], revision: 1 }] });
  expect(screen.queryAllByText("上次截图的译文")).toHaveLength(0);

  emit("translation-started", { source: "Current screenshot", requestId: 3, results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: null },
  ] });
  expect(screen.getAllByText("Current screenshot").length).toBeGreaterThan(0);
  expect(screen.queryAllByText("上次截图的译文")).toHaveLength(0);
  expect(screen.getByRole("button", { name: "截图翻译" })).toBeEnabled();
});

it("preserves the previous result if screenshot selection is cancelled or OCR fails", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  emit("translation-result", { source: "Previous screenshot", requestId: 2, results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: "上次截图的译文" },
  ] });
  emit("screenshot-status", "selecting");
  emit("screenshot-status", "idle");
  expect(screen.getAllByText("上次截图的译文").length).toBeGreaterThan(0);
  emit("screenshot-status", "selecting");
  emit("screenshot-status", "recognizing");
  emit("screenshot-status", "idle");
  emit("screenshot-error", { requestId: 3, message: "未识别到文字" });
  expect(screen.getByText("未识别到文字")).toBeInTheDocument();
  expect(screen.getAllByText("上次截图的译文").length).toBeGreaterThan(0);
  expect(screen.getByRole("button", { name: /当前译为中文.*仅此模型/ })).toBeEnabled();
});

it("prepares the result view before capture restores a window that was showing quick translation", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  emit("quick-translate:open", undefined);
  expect(screen.getByRole("textbox", { name: "输入文本" })).toBeInTheDocument();

  emit("screenshot-status", "selecting");
  // Native capture restores the window before translation-window:open arrives.
  expect(screen.queryByRole("textbox", { name: "输入文本" })).not.toBeInTheDocument();
  emit("translation-window:open", undefined);
  emit("screenshot-status", "recognizing");
  expect(screen.queryByRole("textbox", { name: "输入文本" })).not.toBeInTheDocument();
  emit("screenshot-status", "idle");
  expect(screen.queryByRole("textbox", { name: "输入文本" })).not.toBeInTheDocument();
  emit("translation-started", { source: "Hello", requestId: 10, results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: null },
  ] });
  expect(screen.getByRole("button", { name: /当前译为中文.*仅此模型/ })).toBeInTheDocument();
});

it("restores the quick translation draft when screenshot selection is cancelled", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  emit("quick-translate:open", undefined);
  fireEvent.change(screen.getByRole("textbox", { name: "输入文本" }), { target: { value: "Keep this draft" } });
  emit("screenshot-status", "selecting");
  emit("screenshot-status", "idle");
  expect(screen.getByRole("textbox", { name: "输入文本" })).toHaveValue("Keep this draft");
});

it("starts native capture, shows local OCR progress, and receives normal per-model translation results", async () => {
  render(<MainWindow />);
  const button = await screen.findByRole("button", { name: "截图翻译" });
  fireEvent.click(button);
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("screenshot_translate", undefined));
  emit("screenshot-status", "selecting"); expect(button).toBeDisabled();
  emit("screenshot-status", "recognizing");
  expect(screen.getByRole("status")).toHaveTextContent("正在本地识别截图文字");
  emit("screenshot-status", "idle"); expect(button).toBeDisabled();
  emit("translation-result", { source: "Hello 世界", requestId: 10, targetLanguage: "zh", results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: "你好世界" },
  ] });
  expect(button).toBeEnabled();
  expect(screen.getByRole("button", { name: /当前译为中文.*仅此模型/ })).toBeEnabled();
  expect(screen.getByText("你好世界", { selector: ".translation:not(.text-measure) p" })).toBeInTheDocument();
  expect(mocks.invoke.mock.calls.some(([command]) => command === "translate_text")).toBe(false);
});

it("allows another capture after cancellation or an OCR error", async () => {
  render(<MainWindow />);
  const button = await screen.findByRole("button", { name: "截图翻译" });
  emit("screenshot-status", "selecting"); emit("screenshot-status", "idle");
  expect(button).toBeEnabled();
  emit("screenshot-status", "recognizing"); emit("screenshot-status", "idle");
  emit("screenshot-error", { requestId: 10, message: "选区内未识别到文字，请重新框选清晰的文字区域。" });
  expect(screen.getByText(/选区内未识别到文字/)).toBeInTheDocument();
  fireEvent.click(button);
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("screenshot_translate", undefined));
});

it("keeps earlier model controls usable after an OCR error", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  emit("translation-result", { source: "Hello", requestId: 2, results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: "你好" },
  ] });
  emit("screenshot-error", { requestId: 3, message: "未识别到文字" });
  emit("translation-started", { source: "Hello", requestId: 2, results: [
    { providerId: "deepseek", model: "chat", revision: 1, targetLanguage: "en", translation: null },
  ] });
  expect(screen.getByRole("button", { name: /当前译为英文/ })).toBeEnabled();
});

it("imports optional OCR only after a click and shows success", async () => {
  let complete!: (value: { installed: boolean; installing: boolean }) => void;
  mocks.invoke.mockImplementation((command) => command === "import_enhanced_ocr"
    ? new Promise((resolve) => { complete = resolve; }) : Promise.resolve({ installed: false, installing: false }));
  render(<OcrSettings />);
  fireEvent.click(screen.getByRole("button", { name: "配置 RapidOCR" }));
  const download = await screen.findByRole("button", { name: "导入" });
  await waitFor(() => expect(download).not.toHaveAttribute("aria-disabled", "true"));
  expect(mocks.invoke).not.toHaveBeenCalledWith("import_enhanced_ocr", undefined);
  fireEvent.click(download);
  expect(download).toBeDisabled();


  await act(async () => complete({ installed: true, installing: false }));
  expect(screen.getAllByText("已配置").length).toBeGreaterThan(0);
  expect(screen.getByRole("button", { name: "导入" })).toBeInTheDocument();
  expect(screen.getByRole("link")).toBeInTheDocument();
});

it("keeps import available when opening the official download page fails", async () => {
  mocks.invoke.mockImplementation((command) => command === "open_rapidocr_download"
    ? Promise.reject("无法打开浏览器") : Promise.resolve({ installed: false, installing: false }));
  render(<OcrSettings />);
  fireEvent.click(screen.getByRole("button", { name: "配置 RapidOCR" }));
  const download = await screen.findByRole("link");
  await waitFor(() => expect(download).not.toHaveAttribute("aria-disabled", "true"));
  fireEvent.click(download);
  expect(await screen.findByRole("alert")).toHaveTextContent("无法打开浏览器");
  fireEvent.click(screen.getByRole("button", { name: "导入" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("import_enhanced_ocr", undefined));
  await waitFor(() => expect(screen.getByRole("link")).toHaveAttribute("aria-disabled", "false"));
});

it("shows detected WeChat priority, reports fallback, and saves a custom installation path", async () => {
  mocks.invoke.mockImplementation((command) => Promise.resolve(command === "set_wechat_ocr_path"
    ? { installed: true, installing: false, wechatAvailable: true, wechatPath: "D:\\WeChat\\Weixin\\Weixin.exe" }
    : { installed: true, installing: false, wechatAvailable: true, wechatPath: "C:\\Weixin\\Weixin.exe" }));
  render(<OcrSettings />);
  expect((await screen.findAllByText("已配置")).length).toBeGreaterThan(0);
  expect(screen.getAllByText("已配置")).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "配置微信 OCR" }));
  fireEvent.change(screen.getByLabelText("微信 4.x 程序或安装目录"), { target: { value: "D:\\WeChat\\Weixin\\Weixin.exe" } });
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_wechat_ocr_path", { path: "D:\\WeChat\\Weixin\\Weixin.exe" }));
  emit("ocr-install-status", { installed: true, installing: false, wechatAvailable: true, wechatError: "初始化超时" });
  expect(screen.getByRole("alert")).toHaveTextContent("已尝试使用 RapidOCR");
});

it("retains an invalid path for correction and allows restoring automatic detection", async () => {
  mocks.invoke.mockImplementation((command) => command === "set_wechat_ocr_path"
    ? Promise.reject("微信路径无效") : Promise.resolve({ installed: false, installing: false }));
  render(<OcrSettings />);
  fireEvent.click(screen.getByRole("button", { name: "配置微信 OCR" }));
  fireEvent.change(screen.getByLabelText("微信 4.x 程序或安装目录"), { target: { value: "missing" } });
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("微信路径无效");
  expect(screen.getByLabelText("微信 4.x 程序或安装目录")).toHaveValue("missing");
  mocks.invoke.mockResolvedValue({ installed: false, installing: false });
  fireEvent.change(screen.getByLabelText("微信 4.x 程序或安装目录"), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_wechat_ocr_path", { path: "" }));
});

it("explains setup when neither engine is available and keeps both RapidOCR installation options usable", async () => {
  mocks.invoke.mockResolvedValue({ installed: false, installing: false, wechatAvailable: false });
  render(<OcrSettings />);
  expect(await screen.findByText(/请配置微信路径或安装 RapidOCR/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "配置 RapidOCR" }));
  expect(screen.getByRole("link")).toHaveAttribute("aria-disabled", "false");
  expect(screen.getByRole("button", { name: "导入" })).toBeEnabled();
});

it("reports WeChat-only failure without implying that a fallback engine ran", async () => {
  mocks.invoke.mockResolvedValue({ installed: false, installing: false, wechatAvailable: true, wechatError: "初始化超时" });
  render(<OcrSettings />);
  expect((await screen.findAllByText("未配置")).length).toBeGreaterThan(0);
  expect(screen.getByRole("alert")).toHaveTextContent("请检查路径或安装 RapidOCR");
});

it("uses RapidOCR status when WeChat is absent", async () => {
  mocks.invoke.mockResolvedValue({ installed: true, installing: false, wechatAvailable: false });
  render(<OcrSettings />);
  expect((await screen.findAllByText("已配置")).length).toBeGreaterThan(0);
  expect(screen.getAllByText("已配置").length).toBeGreaterThan(0);
});

it("shows missing-engine screenshot errors without sending text to translation providers", async () => {
  render(<MainWindow />);
  await screen.findByRole("button", { name: "截图翻译" });
  emit("screenshot-status", "recognizing");
  emit("screenshot-status", "idle");
  emit("screenshot-error", { requestId: 20, message: "没有可用的 OCR 引擎，请配置微信或安装 RapidOCR。" });
  expect(screen.getByText(/没有可用的 OCR 引擎/)).toBeInTheDocument();
  expect(mocks.invoke.mock.calls.some(([command]) => command === "translate_text")).toBe(false);
  expect(screen.getByRole("button", { name: "截图翻译" })).toBeEnabled();
});
