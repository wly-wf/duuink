import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ChevronDown, ExternalLink, FolderOpen } from "lucide-react";
import { nativeInvoke } from "../hooks/useUserPreferences";
import { cn } from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

type OcrStatus = {
  installed: boolean;
  installing: boolean;
  wechatAvailable?: boolean;
  wechatPath?: string | null;
  wechatError?: string | null;
};

export function OcrSettings() {
  const [status, setStatus] = useState<OcrStatus>({ installed: false, installing: false });
  const [error, setError] = useState("");
  const [openingDownload, setOpeningDownload] = useState(false);
  const [wechatPath, setWechatPath] = useState("");
  const [savingPath, setSavingPath] = useState(false);
  const [choosingPath, setChoosingPath] = useState(false);
  const [pathResult, setPathResult] = useState("");
  const [pathError, setPathError] = useState("");
  const [loading, setLoading] = useState(true);
  const [configOpen, setConfigOpen] = useState(false);
  const [rapidConfigOpen, setRapidConfigOpen] = useState(false);
  const pathEdited = useRef(false);

  useEffect(() => {
    let disposed = false;
    void nativeInvoke<OcrStatus>("get_ocr_status")
      .then((value) => {
        if (!disposed && value) {
          setStatus(value);
          if (!pathEdited.current) setWechatPath(value.wechatPath ?? "");
        }
      })
      .catch((error) => { if (!disposed) setError(String(error)); })
      .finally(() => { if (!disposed) setLoading(false); });
    const statusListener = listen<OcrStatus>("ocr-install-status", ({ payload }) => {
      if (!disposed) setStatus(payload);
    });
    return () => {
      disposed = true;
      void statusListener.then((off) => off());
    };
  }, []);

  async function openDownload() {
    setOpeningDownload(true);
    setError("");
    try {
      await nativeInvoke<void>("open_rapidocr_download");
    } catch (error) {
      setError(String(error));
    } finally {
      setOpeningDownload(false);
    }
  }

  async function install() {
    setError("");
    setStatus((value) => ({ ...value, installing: true }));
    try {
      setStatus(await nativeInvoke<OcrStatus>("import_enhanced_ocr"));
    } catch (error) {
      setError(String(error));
      setStatus((value) => ({ ...value, installing: false }));
    }
  }

  async function chooseWechatPath() {
    setChoosingPath(true);
    setError("");
    setPathResult("");
    setPathError("");
    try {
      const path = await nativeInvoke<string | null>("choose_wechat_ocr_path");
      if (path) {
        setWechatPath(path);
        pathEdited.current = true;
      }
    } catch (error) {
      setPathError(String(error));
    } finally {
      setChoosingPath(false);
    }
  }

  async function saveWechatPath() {
    setSavingPath(true);
    setError("");
    setPathResult("");
    setPathError("");
    try {
      const value = await nativeInvoke<OcrStatus>("set_wechat_ocr_path", { path: wechatPath });
      if (value) {
        setStatus(value);
        setWechatPath(value.wechatPath ?? "");
        pathEdited.current = false;
        setPathResult(
          value.wechatAvailable
            ? "已保存，微信 OCR 组件检测通过。"
            : "已恢复自动检测，未找到微信 OCR 组件。",
        );
      }
    } catch (error) {
      setPathError(String(error));
    } finally {
      setSavingPath(false);
    }
  }

  return (
    <div className="ocr-settings divide-y divide-border">
      <div>
        <div className="preference-setting-row ocr-engine-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
          <div className="ocr-engine-label flex min-w-0 flex-wrap items-center gap-2">
            <strong className="text-[13px] font-medium text-foreground">微信 OCR</strong>
            <Badge
              variant={status.wechatAvailable ? "success" : "secondary"}
              className={cn("ocr-status-badge", status.wechatAvailable && "is-ready")}
              role="status"
            >
              <span
                className={cn(
                  "size-1.5 rounded-full",
                  loading
                    ? "animate-pulse bg-muted-foreground/60"
                    : status.wechatAvailable
                      ? "bg-emerald-500"
                      : "bg-muted-foreground/45",
                )}
                aria-hidden="true"
              />
              {loading ? "检测中…" : status.wechatAvailable ? "已配置" : "未配置"}
            </Badge>
          </div>
          <Button
            variant="outline"
            size="sm"
            className={cn("secondary gap-1 font-normal", configOpen && "border-border-strong bg-accent/70")}
            aria-label="配置微信 OCR"
            aria-expanded={configOpen}
            aria-controls="wechat-ocr-config"
            onClick={() => setConfigOpen((value) => !value)}
          >
            <span>{configOpen ? "收起配置" : "配置"}</span>
            <ChevronDown
              className={cn("size-3.5 text-muted-foreground transition-transform duration-150 ease-[var(--ease-spring)]", configOpen && "rotate-180")}
              strokeWidth={1.6}
              aria-hidden="true"
            />
          </Button>
        </div>
        {configOpen && (
          <div className="wechat-ocr-path space-y-2.5 border-t border-border bg-surface-subtle/85 px-4 py-3.5 animate-in fade-in-0 slide-in-from-top-1 duration-150" id="wechat-ocr-config">
            <label htmlFor="wechat-ocr-path" className="block text-xs font-medium text-muted-foreground">
              微信 4.x 程序或安装目录
            </label>
            <div className="wechat-ocr-path-controls flex flex-wrap items-center gap-2">
              <div className="wechat-ocr-path-field relative flex min-w-[200px] flex-1 items-center">
                <Input
                  autoComplete="off"
                  id="wechat-ocr-path"
                  disabled={savingPath || choosingPath}
                  value={wechatPath}
                  onChange={(event) => {
                    pathEdited.current = true;
                    setPathResult("");
                    setPathError("");
                    setWechatPath(event.target.value);
                  }}
                  placeholder="例如 D:\WeChat\Weixin\Weixin.exe"
                  className="pr-8"
                />
                <button
                  className="wechat-ocr-browse absolute right-1 inline-grid size-6 place-items-center rounded-[5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
                  type="button"
                  aria-label="选择微信程序路径"
                  title="选择微信程序路径"
                  disabled={savingPath || choosingPath}
                  onClick={() => void chooseWechatPath()}
                >
                  <FolderOpen className="size-3.5" strokeWidth={1.5} aria-hidden="true" />
                </button>
              </div>
              <Button
                variant="outline"
                size="sm"
                className="secondary shrink-0 font-normal"
                disabled={savingPath || choosingPath || status.installing}
                onClick={() => void saveWechatPath()}
              >
                {savingPath ? "检测中…" : "保存并检测"}
              </Button>
            </div>
            {pathError ? (
              <p className="ocr-path-result is-error text-xs text-destructive" role="alert">
                路径检查失败，请确认微信程序及 OCR 组件。{pathError}
              </p>
            ) : (
              <p
                className={cn(
                  "ocr-path-result text-xs",
                  pathResult
                    ? status.wechatAvailable
                      ? "is-success text-emerald-700 dark:text-emerald-300"
                      : "is-error text-destructive"
                    : "text-muted-foreground",
                )}
                role={pathResult ? "status" : undefined}
              >
                {pathResult || "留空并保存，恢复自动检测。"}
              </p>
            )}
          </div>
        )}
      </div>

      <div>
        <div className="preference-setting-row ocr-engine-row flex min-h-[52px] flex-wrap items-center justify-between gap-3 px-4 py-2.5">
          <div className="ocr-engine-label flex min-w-0 flex-wrap items-center gap-2">
            <strong className="text-[13px] font-medium text-foreground">RapidOCR</strong>
            <Badge
              variant={status.installed ? "success" : "secondary"}
              className={cn("ocr-status-badge", status.installed && "is-ready")}
              role="status"
            >
              <span
                className={cn(
                  "size-1.5 rounded-full",
                  loading
                    ? "animate-pulse bg-muted-foreground/60"
                    : status.installed
                      ? "bg-emerald-500"
                      : "bg-muted-foreground/45",
                )}
                aria-hidden="true"
              />
              {loading ? "检测中…" : status.installed ? "已配置" : "未配置"}
            </Badge>
          </div>
          <Button
            variant="outline"
            size="sm"
            className={cn("secondary gap-1 font-normal", rapidConfigOpen && "border-border-strong bg-accent/70")}
            aria-label="配置 RapidOCR"
            aria-expanded={rapidConfigOpen}
            aria-controls="rapid-ocr-config"
            onClick={() => setRapidConfigOpen((value) => !value)}
          >
            <span>{rapidConfigOpen ? "收起配置" : "配置"}</span>
            <ChevronDown
              className={cn("size-3.5 text-muted-foreground transition-transform duration-150 ease-[var(--ease-spring)]", rapidConfigOpen && "rotate-180")}
              strokeWidth={1.6}
              aria-hidden="true"
            />
          </Button>
        </div>
        {rapidConfigOpen && (
          <div className="wechat-ocr-path rapid-ocr-config border-t border-border bg-surface-subtle/85 px-4 py-3.5 animate-in fade-in-0 slide-in-from-top-1 duration-150" id="rapid-ocr-config">
            <div className="rapid-ocr-config-row flex flex-wrap items-center justify-between gap-3">
              <a
                className="rapid-ocr-download-link inline-flex min-w-[180px] flex-1 items-center gap-1 truncate text-xs text-muted-foreground underline decoration-border underline-offset-4 transition-colors hover:text-foreground aria-disabled:pointer-events-none aria-disabled:opacity-50"
                href="https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0"
                aria-disabled={loading || status.installing || openingDownload}
                onClick={(event) => {
                  event.preventDefault();
                  if (!loading && !status.installing && !openingDownload) void openDownload();
                }}
              >
                <span className="truncate">https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0</span>
                <ExternalLink className="size-3 shrink-0 opacity-60" strokeWidth={1.5} aria-hidden="true" />
              </a>
              <div className="ocr-settings-actions shrink-0">
                <Button
                  variant="outline"
                  size="sm"
                  className="secondary font-normal"
                  disabled={loading || status.installing}
                  onClick={() => void install()}
                >
                  {status.installing ? "导入中…" : "导入"}
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>

      {!loading && !status.wechatAvailable && !status.installed && !error && (
        <p className="ocr-settings-warning bg-surface-subtle/80 px-4 py-2.5 text-xs text-muted-foreground" role="status">
          请配置微信路径或安装 RapidOCR，以启用截图翻译。
        </p>
      )}
      {(error || status.wechatError) && (
        <div className="ocr-settings-error space-y-1.5 bg-destructive/8 px-4 py-3 text-xs text-destructive" role="alert">
          <p>
            {error
              ? "操作失败，请查看详情后重试。"
              : status.installed
                ? "微信识别失败，已尝试使用 RapidOCR。"
                : "微信识别失败，请检查路径或安装 RapidOCR。"}
          </p>
          <details className="text-muted-foreground">
            <summary className="cursor-pointer font-medium text-destructive/90">错误详情</summary>
            <p className="mt-1 break-all font-mono text-[11px]">{error || status.wechatError}</p>
          </details>
        </div>
      )}
    </div>
  );
}
