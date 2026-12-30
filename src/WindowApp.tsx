import React, { useEffect } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { TooltipProvider } from "@/components/ui/tooltip";
import { WindowResizeHandles } from "@/components/WindowResizeHandles";
import "./styles/globals.css";

const MainWindow = React.lazy(() => import("./windows/MainWindow").then(({ MainWindow }) => ({ default: MainWindow })));
const SettingsWindow = React.lazy(() => import("./windows/SettingsWindow").then(({ SettingsWindow }) => ({ default: SettingsWindow })));
const AddProviderWindow = React.lazy(() => import("./windows/AddProviderWindow").then(({ AddProviderWindow }) => ({ default: AddProviderWindow })));

export function WindowApp() {
  useEffect(() => {
    const disableDefaultContextMenu = (event: globalThis.MouseEvent) => {
      if (!(event.target as HTMLElement).closest("input, textarea, .text-content")) event.preventDefault();
    };
    document.addEventListener("contextmenu", disableDefaultContextMenu);
    return () => document.removeEventListener("contextmenu", disableDefaultContextMenu);
  }, []);

  let label = "main";
  try {
    label = getCurrentWebviewWindow().label;
  } catch {
    label = new URLSearchParams(window.location.search).get("window") ?? "main";
  }

  let content: React.ReactNode;
  if (label === "settings") content = <SettingsWindow />;
  else if (label === "add-provider") content = <AddProviderWindow />;
  else content = <MainWindow />;

  return (
    <TooltipProvider delayDuration={280}>
      {content}
      <WindowResizeHandles />
    </TooltipProvider>
  );
}
