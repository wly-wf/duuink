import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ApiKeyInput,
  AvailableModelsDialog,
  ExpandableText,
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

  it("embeds a centered hairline seam pill on the divider when source text overflows and toggles cleanly", async () => {
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const height = this.classList.contains("text-measure") ? 124 : 66;
      return {
        x: 0,
        y: 0,
        width: 380,
        height,
        top: 0,
        right: 380,
        bottom: height,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect;
    });

    try {
      const { container } = render(
        <ExpandableText
          kind="source"
          text={"全端默认网络策略调整为「代理优先」".repeat(8)}
          contentClassName="pr-7"
          fontSize={16}
          withDivider
        />,
      );

      const button = await screen.findByRole("button", { name: "展开完整原文" });
      expect(button).toHaveTextContent("");
      expect(button).toHaveAttribute("aria-expanded", "false");
      expect(button).not.toHaveAttribute("title");

      // Divider integrates the icon-only expand pill directly outside the text frame.
      const divider = container.querySelector(".translation-divider.source-expand-seam");
      expect(divider).toBeInTheDocument();
      expect(divider).toContainElement(button);
      expect(container.querySelector(".text-content-frame")).not.toContainElement(button);
      expect(container.querySelector(".source-expandable")).toHaveClass("is-clamped");

      fireEvent.click(button);
      expect(button).toHaveTextContent("");
      expect(button).toHaveAttribute("aria-label", "收起完整原文");
      expect(button).toHaveAttribute("aria-expanded", "true");
      expect(container.querySelector(".source-expandable")).toHaveClass("is-expanded");
      expect(container.querySelector(".source-expandable")).not.toHaveClass("is-clamped");
    } finally {
      rectSpy.mockRestore();
    }
  });

  it("renders a plain divider hairline without an expand pill when source text fits within three lines", async () => {
    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return {
        x: 0,
        y: 0,
        width: 380,
        height: 44,
        top: 0,
        right: 380,
        bottom: 44,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect;
    });

    try {
      const { container } = render(
        <ExpandableText
          kind="source"
          text="简短原文内容"
          contentClassName="pr-7"
          fontSize={14}
          withDivider
        />,
      );

      await new Promise((resolve) => window.requestAnimationFrame(() => resolve(undefined)));
      expect(container.querySelector(".translation-divider")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "展开完整原文" })).not.toBeInTheDocument();
    } finally {
      rectSpy.mockRestore();
    }
  });

  it("sets language attributes and injects non-intrusive <wbr> break points in long domains without altering textContent", () => {
    const sourceText = "开代理使用时固定 linux.do 与 challenges.cloudflare.com 为同一节点";
    const { container, rerender } = render(<ExpandableText kind="source" text={sourceText} />);

    const sourceContent = container.querySelector(".source:not(.text-measure)");
    const sourceMeasure = container.querySelector(".source.text-measure");
    expect(sourceContent).toHaveAttribute("lang", "zh-CN");
    expect(sourceMeasure).toHaveAttribute("lang", "zh-CN");
    expect(sourceContent).toHaveTextContent(sourceText);
    // challenges.cloudflare.com gets 2 <wbr> hints (after challenges. and cloudflare.), while short linux.do stays intact.
    expect(sourceContent?.querySelectorAll("wbr")).toHaveLength(2);

    const englishText = "Pin linux.do and https://github.com/wly-wf/duuink to the same node.";
    rerender(<ExpandableText kind="translation" text={englishText} />);
    const translationContent = container.querySelector(".translation:not(.text-measure)");
    expect(translationContent).toHaveAttribute("lang", "en-US");
    expect(translationContent).toHaveTextContent(englishText);
    expect(translationContent?.querySelectorAll("wbr").length).toBeGreaterThanOrEqual(4);
  });
});
