import { Suspense } from "react";
import { act, render } from "@testing-library/react";
import { vi } from "vitest";
import { WindowApp } from "../WindowApp";

// Exercise the same lazy window routing used by the desktop entry point.
export async function renderWindowApp() {
  const result = render(<Suspense fallback={null}><WindowApp /></Suspense>);
  await act(async () => {
    await vi.dynamicImportSettled();
  });
  return result;
}
