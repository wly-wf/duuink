import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ApiKeyInput,
  AvailableModelsDialog,
  FontSizeStepper,
  ModelPicker,
  SegmentedControl,
} from "../components/sharedUI";
import { SETTINGS_PROVIDERS } from "../lib/providerCatalog";

afterEach(cleanup);

describe("Redesigned commercial interactive controls", () => {
  it("supports roving keyboard navigation on SegmentedControl", () => {
    const onChange = vi.fn();
    render(
      <SegmentedControl
        ariaLabel="颜色模式"
        value="light"
        options={[
          { value: "light", label: "浅色", icon: "light" },
          { value: "dark", label: "深色", icon: "dark" },
          { value: "system", label: "跟随系统", icon: "system" },
        ]}
        onChange={onChange}
      />,
    );

    const group = screen.getByRole("radiogroup", { name: "颜色模式" });
    fireEvent.keyDown(group, { key: "ArrowRight" });
    expect(onChange).toHaveBeenLastCalledWith("dark");

    fireEvent.keyDown(group, { key: "End" });
    expect(onChange).toHaveBeenLastCalledWith("system");

    fireEvent.keyDown(group, { key: "Home" });
    expect(onChange).toHaveBeenLastCalledWith("light");
  });

  it("supports horizontal minus/plus stepping and keyboard bounds on FontSizeStepper", () => {
    const onChange = vi.fn();
    render(
      <FontSizeStepper
        ariaLabel="原文字号"
        value={14}
        limits={{ min: 12, max: 20 }}
        onChange={onChange}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "减小原文字号" }));
    expect(onChange).toHaveBeenLastCalledWith(13);

    fireEvent.click(screen.getByRole("button", { name: "增大原文字号" }));
    expect(onChange).toHaveBeenLastCalledWith(15);

    const spinbutton = screen.getByRole("spinbutton", { name: "原文字号" });
    expect(spinbutton).toHaveTextContent("14px");
    fireEvent.keyDown(spinbutton, { key: "End" });
    expect(onChange).toHaveBeenLastCalledWith(20);
  });

  it("clears and toggles visibility on ApiKeyInput", () => {
    const onChange = vi.fn();
    render(<ApiKeyInput id="test-key" value="sk-secret-123" onChange={onChange} />);

    const input = document.getElementById("test-key") as HTMLInputElement;
    expect(input.type).toBe("password");

    const toggle = screen.getByRole("button", { name: "显示 API Key" });
    fireEvent.click(toggle);
    expect(input.type).toBe("text");
    expect(screen.getByRole("button", { name: "隐藏 API Key" })).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(screen.getByRole("button", { name: "清空 API Key" }));
    expect(onChange).toHaveBeenCalledWith("");
  });

  it("filters large ModelPicker lists and supports keyboard selection", () => {
    const onChange = vi.fn();
    const choices = Array.from({ length: 6 }, (_, index) => ({
      id: `deepseek::model-${index + 1}`,
      providerId: "deepseek" as const,
      model: `model-${index + 1}`,
      vendor: "DeepSeek",
    }));

    render(
      <ModelPicker
        ariaLabel="选择翻译模型"
        value={choices[0].id}
        choices={choices}
        onChange={onChange}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "选择翻译模型" }));
    const searchInput = screen.getByLabelText("筛选模型");
    fireEvent.change(searchInput, { target: { value: "model-5" } });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    fireEvent.keyDown(searchInput, { key: "Enter" });
    expect(onChange).toHaveBeenCalledWith(choices[4]);
  });

  it("filters models in AvailableModelsDialog and clears search on Escape before closing", () => {
    const onClose = vi.fn();
    const onToggle = vi.fn();
    render(
      <AvailableModelsDialog
        provider={SETTINGS_PROVIDERS[0]}
        models={["deepseek-chat", "deepseek-reasoner", "deepseek-coder"]}
        selectedModels={["deepseek-chat"]}
        isLoading={false}
        fetchError=""
        closeButtonRef={{ current: null }}
        restoreFocusRef={{ current: null }}
        onToggle={onToggle}
        onClose={onClose}
        onRetry={vi.fn()}
      />,
    );

    const search = screen.getByLabelText("搜索可用模型");
    fireEvent.change(search, { target: { value: "reasoner" } });
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "添加模型 deepseek-reasoner" })).toBeInTheDocument();

    fireEvent.keyDown(search, { key: "Escape" });
    expect(search).toHaveValue("");
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
  });
});
