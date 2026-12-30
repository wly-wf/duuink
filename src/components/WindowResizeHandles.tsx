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
  { direction: "North", className: "inset-x-2 top-0 h-[4px] cursor-ns-resize z-[70]" },
  { direction: "South", className: "inset-x-2 bottom-0 h-[4px] cursor-ns-resize z-[70]" },
  { direction: "West", className: "inset-y-2 left-0 w-[4px] cursor-ew-resize z-[70]" },
  { direction: "East", className: "inset-y-2 right-0 w-[4px] cursor-ew-resize z-[70]" },
  { direction: "NorthWest", className: "left-0 top-0 size-2.5 cursor-nwse-resize z-[71]" },
  { direction: "NorthEast", className: "right-0 top-0 size-2.5 cursor-nesw-resize z-[71]" },
  { direction: "SouthWest", className: "bottom-0 left-0 size-2.5 cursor-nesw-resize z-[71]" },
  { direction: "SouthEast", className: "bottom-0 right-0 size-2.5 cursor-nwse-resize z-[71]" },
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
