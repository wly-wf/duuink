import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { OcrSettings } from "./OcrSettings";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), listeners: new Map<string, (event: { payload: unknown }) => void>() }));
vi.mock("./useUserPreferences", () => ({ nativeInvoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((name: string, callback: (event: { payload: unknown }) => void) => {
  mocks.listeners.set(name, callback);
  return Promise.resolve(() => mocks.listeners.delete(name));
}) }));
beforeEach(() => {
  mocks.listeners.clear();
  mocks.invoke.mockReset().mockResolvedValue({ installed: false, installing: false, wechatAvailable: true, wechatPath: "D:\\WeChat\\Weixin.exe" });
});
afterEach(cleanup);

it("shows compact engine status and keeps configuration collapsed until requested", async () => {
  render(<OcrSettings />);
  await screen.findByText("优先使用");
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(screen.getByText("识别说明").closest("details")).not.toHaveAttribute("open");
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "D:\\Custom\\Weixin.exe" } });
  fireEvent.click(screen.getByRole("button", { name: "收起配置" }));
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  expect(screen.getByRole("textbox")).toHaveValue("D:\\Custom\\Weixin.exe");
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_wechat_ocr_path", { path: "D:\\Custom\\Weixin.exe" }));
  const success = await screen.findByText("已保存，微信 OCR 组件检测通过。");
  expect(success).toHaveClass("is-success");
  expect(success.closest("#wechat-ocr-config")).not.toBeNull();
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "E:\\OtherWeChat" } });
  expect(screen.queryByText("已保存，微信 OCR 组件检测通过。")).toBeNull();
});

it("keeps download feedback visible and updates to the installed fallback state", async () => {
  let complete!: (status: unknown) => void;
  mocks.invoke.mockImplementation((command: string) => command === "install_enhanced_ocr"
    ? new Promise((resolve) => { complete = resolve; })
    : Promise.resolve({ installed: false, installing: false, wechatAvailable: true }));
  render(<OcrSettings />);
  await screen.findByText("优先使用");
  fireEvent.click(screen.getByRole("button", { name: "下载" }));
  act(() => mocks.listeners.get("ocr-install-progress")!({ payload: 45 }));
  expect(screen.getByRole("progressbar")).toHaveAttribute("value", "45");
  expect(screen.getByRole("button", { name: "导入" })).toBeDisabled();
  await act(async () => complete({ installed: true, installing: false, wechatAvailable: true }));
  expect(screen.getByText("备用已就绪")).toBeInTheDocument();
  expect(screen.queryByRole("progressbar")).toBeNull();
  expect(screen.queryByRole("button", { name: "下载" })).toBeNull();
});

it("explains how to enable screenshot translation when neither engine is available", async () => {
  mocks.invoke.mockResolvedValue({ installed: false, installing: false, wechatAvailable: false });
  render(<OcrSettings />);
  await screen.findByText("请配置微信路径或安装 RapidOCR，以启用截图翻译。");
  expect(screen.getByText("未检测到")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "下载" })).toBeEnabled();
});

it("shows actionable failure feedback while collapsing technical error details", async () => {
  mocks.invoke.mockResolvedValue({ installed: true, installing: false, wechatAvailable: true, wechatError: "OCR helper timeout" });
  render(<OcrSettings />);
  await screen.findByText("识别异常");
  expect(screen.getByRole("alert")).toHaveTextContent("微信识别失败，已尝试使用 RapidOCR。");
  expect(screen.getByText("错误详情").closest("details")).not.toHaveAttribute("open");
});

it("fills a selected program path without saving until the user confirms", async () => {
  mocks.invoke.mockImplementation((command: string) => command === "choose_wechat_ocr_path"
    ? Promise.resolve("E:\\Tencent\\Weixin.exe")
    : Promise.resolve({ installed: false, installing: false, wechatAvailable: true, wechatPath: "D:\\WeChat\\Weixin.exe" }));
  render(<OcrSettings />);
  await screen.findByText("优先使用");
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  fireEvent.click(screen.getByRole("button", { name: "选择微信程序路径" }));
  await waitFor(() => expect(screen.getByRole("textbox")).toHaveValue("E:\\Tencent\\Weixin.exe"));
  expect(mocks.invoke.mock.calls.some(([command]) => command === "set_wechat_ocr_path")).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("set_wechat_ocr_path", { path: "E:\\Tencent\\Weixin.exe" }));
});

it("keeps the edited path when the file picker is cancelled", async () => {
  mocks.invoke.mockImplementation((command: string) => command === "choose_wechat_ocr_path"
    ? Promise.resolve(null)
    : Promise.resolve({ installed: false, installing: false, wechatAvailable: true }));
  render(<OcrSettings />);
  await screen.findByText("优先使用");
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "E:\\MyWeChat" } });
  fireEvent.click(screen.getByRole("button", { name: "选择微信程序路径" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "选择微信程序路径" })).toBeEnabled());
  expect(screen.getByRole("textbox")).toHaveValue("E:\\MyWeChat");
});

it("reports when restoring automatic detection cannot find WeChat components", async () => {
  mocks.invoke.mockResolvedValue({ installed: false, installing: false, wechatAvailable: false });
  render(<OcrSettings />);
  await screen.findByText("未检测到");
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  expect(await screen.findByText("已恢复自动检测，未找到微信 OCR 组件。")).toHaveClass("is-error");
});

it("reports a failed path check without displaying a success message", async () => {
  mocks.invoke.mockImplementation((command: string) => command === "set_wechat_ocr_path"
    ? Promise.reject("未找到微信 OCR 插件")
    : Promise.resolve({ installed: false, installing: false, wechatAvailable: true }));
  render(<OcrSettings />);
  await screen.findByText("优先使用");
  fireEvent.click(screen.getByRole("button", { name: "配置路径" }));
  fireEvent.click(screen.getByRole("button", { name: "保存并检测" }));
  const failure = await screen.findByRole("alert");
  expect(failure).toHaveClass("is-error");
  expect(failure.closest("#wechat-ocr-config")).not.toBeNull();
  expect(failure).toHaveTextContent("路径检查失败，请确认微信程序及 OCR 组件。未找到微信 OCR 插件");
  expect(failure.querySelector("details")).toBeNull();
  expect(screen.queryByText("已保存，微信 OCR 组件检测通过。")).toBeNull();
  expect(screen.queryByText("操作失败，请查看详情后重试。")).toBeNull();
});
