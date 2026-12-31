import { getCurrentWindow } from "@tauri-apps/api/window";
import type { MouseEvent } from "react";
import { isTauriDesktop } from "@/hooks/useUserPreferences";

export type ResizeDirection =
  | "North"
  | "South"
  | "East"
  | "West"
  | "NorthWest"
  | "NorthEast"
  | "SouthWest"
  | "SouthEast";

const RESIZE_HANDLES: { direction: ResizeDirection; className: string }[] = [
  { direction: "North", className: "left-[calc(var(--window-resize-inset)+12px)] right-[calc(var(--window-resize-inset)+12px)] top-[var(--window-resize-inset)] h-[5px] cursor-ns-resize z-[70]" },
  { direction: "South", className: "left-[calc(var(--window-resize-inset)+12px)] right-[calc(var(--window-resize-inset)+12px)] bottom-[var(--window-resize-inset)] h-[5px] cursor-ns-resize z-[70]" },
  { direction: "West", className: "top-[calc(var(--window-resize-inset)+12px)] bottom-[calc(var(--window-resize-inset)+12px)] left-[var(--window-resize-inset)] w-[5px] cursor-ew-resize z-[70]" },
  { direction: "East", className: "top-[calc(var(--window-resize-inset)+12px)] bottom-[calc(var(--window-resize-inset)+12px)] right-[var(--window-resize-inset)] w-[5px] cursor-ew-resize z-[70]" },
  { direction: "NorthWest", className: "left-[var(--window-resize-inset)] top-[var(--window-resize-inset)] size-3 cursor-nwse-resize z-[71]" },
  { direction: "NorthEast", className: "right-[var(--window-resize-inset)] top-[var(--window-resize-inset)] size-3 cursor-nesw-resize z-[71]" },
  { direction: "SouthWest", className: "bottom-[var(--window-resize-inset)] left-[var(--window-resize-inset)] size-3 cursor-nesw-resize z-[71]" },
  { direction: "SouthEast", className: "bottom-[var(--window-resize-inset)] right-[var(--window-resize-inset)] size-3 cursor-nwse-resize z-[71]" },
];

/**
 * Invisible native resize perimeter for frameless Windows windows (decorations: false
 * + WM_NCCALCSIZE client extension), delegating directly to OS-level SC_SIZE dragging.
 */
export function WindowResizeHandles() {
  function beginResize(direction: ResizeDirection, event: MouseEvent<HTMLDivElement>) {
    if (event.button !== 0 || !isTauriDesktop() || document.documentElement.dataset.windowMaximized === "true") return;
    event.preventDefault();
    event.stopPropagation();
    window.dispatchEvent(new Event("window-manual-resize"));
    void getCurrentWindow().startResizeDragging(direction).catch(() => undefined);
  }

  return (
    <>
      {RESIZE_HANDLES.map(({ direction, className }) => (
        <div
          key={direction}
          aria-hidden="true"
          data-resize-direction={direction}
          onMouseDown={(event) => beginResize(direction, event)}
          className={`window-resize-handle fixed select-none ${className}`}
        />
      ))}
    </>
  );
}
