import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ startResizeDragging: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startResizeDragging: mocks.startResizeDragging,
  }),
}));

import { WindowResizeHandles } from "../components/WindowResizeHandles";

describe("WindowResizeHandles", () => {
  beforeEach(() => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
    mocks.startResizeDragging.mockReset().mockResolvedValue(undefined);
  });

  afterEach(() => {
    delete document.documentElement.dataset.windowMaximized;
    cleanup();
  });

  it("renders all 8 resize handles and starts native resize dragging on left mouse down", () => {
    const { container } = render(<WindowResizeHandles />);
    const handles = container.querySelectorAll<HTMLElement>("[data-resize-direction]");
    expect(handles).toHaveLength(8);

    const southEast = container.querySelector<HTMLElement>('[data-resize-direction="SouthEast"]')!;
    fireEvent.mouseDown(southEast, { button: 2 });
    expect(mocks.startResizeDragging).not.toHaveBeenCalled();

    fireEvent.mouseDown(southEast, { button: 0 });
    expect(mocks.startResizeDragging).toHaveBeenCalledWith("SouthEast");

    const manualResizeSpy = vi.fn();
    window.addEventListener("window-manual-resize", manualResizeSpy);
    const west = container.querySelector<HTMLElement>('[data-resize-direction="West"]')!;
    fireEvent.mouseDown(west, { button: 0 });
    expect(mocks.startResizeDragging).toHaveBeenCalledWith("West");
    expect(manualResizeSpy).toHaveBeenCalledTimes(1);
    window.removeEventListener("window-manual-resize", manualResizeSpy);
  });

  it("ignores resize dragging while the window is maximized", () => {
    document.documentElement.dataset.windowMaximized = "true";
    const { container } = render(<WindowResizeHandles />);

    const southEast = container.querySelector<HTMLElement>('[data-resize-direction="SouthEast"]')!;
    fireEvent.mouseDown(southEast, { button: 0 });
    expect(mocks.startResizeDragging).not.toHaveBeenCalled();
  });
});
