import { beforeEach, expect, it, vi } from "vitest";
import { loadSystemFont } from "../lib/systemFonts";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
beforeEach(() => invoke.mockReset());

it("reuses installed font families for source and translation", async () => {
  invoke.mockResolvedValue("Microsoft YaHei");
  const [source, translation] = await Promise.all([loadSystemFont("system-0000000000000001"), loadSystemFont("system-0000000000000001")]);
  expect(source).toBe('"Microsoft YaHei"');
  expect(translation).toBe(source);
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke).toHaveBeenCalledWith("resolve_system_font", { id: "system-0000000000000001" });
});
it("retries unavailable system fonts", async () => {
  invoke.mockRejectedValueOnce(new Error("missing")).mockResolvedValueOnce("Arial");
  await expect(loadSystemFont("system-0000000000000002")).rejects.toThrow("missing");
  await expect(loadSystemFont("system-0000000000000002")).resolves.toBe('"Arial"');
  expect(invoke).toHaveBeenCalledTimes(2);
});
it("rejects retired imported-font IDs and paths without requesting files", async () => {
  await expect(loadSystemFont("0000000000000001")).rejects.toThrow();
  await expect(loadSystemFont("../font.ttf")).rejects.toThrow();
  expect(invoke).not.toHaveBeenCalled();
});
