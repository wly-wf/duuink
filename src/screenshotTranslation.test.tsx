import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MainWindow } from "./MainWindow";
import { OcrSettings } from "./OcrSettings";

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

it("starts native capture, shows local OCR progress, and receives normal per-model translation results", async () => {
  render(<MainWindow />);
  const button = await screen.findByRole("button", { name: "截图翻译" });
  fireEvent.click(button);
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("screenshot_translate", undefined));
  emit("screenshot-status", "selecting"); expect(button).toBeDisabled();
  emit("screenshot-status", "recognizing");
  expect(screen.getByRole("status")).toHaveTextContent("正在本地识别截图文字");
  emit("screenshot-status", "idle"); expect(button).toBeEnabled();
  emit("translation-result", { source: "Hello 世界", requestId: 10, targetLanguage: "zh", results: [
    { providerId: "deepseek", model: "chat", revision: 0, targetLanguage: "zh", translation: "你好世界" },
  ] });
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

it("installs optional OCR only after a click and shows progress and success", async () => {
  let complete!: (value: { installed: boolean; installing: boolean }) => void;
  mocks.invoke.mockImplementation((command) => command === "install_enhanced_ocr"
    ? new Promise((resolve) => { complete = resolve; }) : Promise.resolve({ installed: false, installing: false }));
  render(<OcrSettings />);
  const download = await screen.findByRole("button", { name: "下载" });
  await waitFor(() => expect(download).toBeEnabled());
  expect(mocks.invoke).not.toHaveBeenCalledWith("install_enhanced_ocr", undefined);
  fireEvent.click(download);
  expect(download).toBeDisabled();
  emit("ocr-install-progress", 50);
  expect(screen.getByText(/50%/)).toBeInTheDocument();
  await act(async () => complete({ installed: true, installing: false }));
  expect(screen.getByText("已启用")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "导入" })).not.toBeInTheDocument();
});

it("keeps offline import available after a failed download", async () => {
  mocks.invoke.mockImplementation((command) => command === "install_enhanced_ocr"
    ? Promise.reject("下载失败，请检查代理") : Promise.resolve({ installed: false, installing: false }));
  render(<OcrSettings />);
  const download = await screen.findByRole("button", { name: "下载" });
  await waitFor(() => expect(download).toBeEnabled());
  fireEvent.click(download);
  expect(await screen.findByRole("alert")).toHaveTextContent("下载失败，请检查代理");
  fireEvent.click(screen.getByRole("button", { name: "导入" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("import_enhanced_ocr", undefined));
  await waitFor(() => expect(screen.getByRole("button", { name: "下载" })).toBeEnabled());
});

it("shows detected WeChat priority, reports fallback, and saves a custom installation path", async () => {
  mocks.invoke.mockImplementation((command) => Promise.resolve(command === "set_wechat_ocr_path"
    ? { installed: true, installing: false, wechatAvailable: true, wechatPath: "D:\\WeChat\\Weixin\\Weixin.exe" }
    : { installed: true, installing: false, wechatAvailable: true, wechatPath: "C:\\Weixin\\Weixin.exe" }));
  render(<OcrSettings />);
  expect(await screen.findByText("优先使用")).toBeInTheDocument();
  expect(screen.getByText("备用已就绪")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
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
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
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
  expect(screen.getByRole("button", { name: "下载" })).toBeEnabled();
  expect(screen.getByRole("button", { name: "导入" })).toBeEnabled();
});

it("reports WeChat-only failure without implying that a fallback engine ran", async () => {
  mocks.invoke.mockResolvedValue({ installed: false, installing: false, wechatAvailable: true, wechatError: "初始化超时" });
  render(<OcrSettings />);
  expect(await screen.findByText("未安装")).toBeInTheDocument();
  expect(screen.getByRole("alert")).toHaveTextContent("请检查路径或安装 RapidOCR");
});

it("uses RapidOCR status when WeChat is absent", async () => {
  mocks.invoke.mockResolvedValue({ installed: true, installing: false, wechatAvailable: false });
  render(<OcrSettings />);
  expect(await screen.findByText("已启用")).toBeInTheDocument();
  expect(screen.getByText("已启用")).toBeInTheDocument();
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
