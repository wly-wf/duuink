import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { nativeInvoke } from "../hooks/useUserPreferences";

type OcrStatus = { installed: boolean; installing: boolean; wechatAvailable?: boolean; wechatPath?: string | null; wechatError?: string | null };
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
    void nativeInvoke<OcrStatus>("get_ocr_status").then((value) => { if (!disposed && value) { setStatus(value); if (!pathEdited.current) setWechatPath(value.wechatPath ?? ""); } }).catch((error) => { if (!disposed) setError(String(error)); }).finally(() => { if (!disposed) setLoading(false); });
    const statusListener = listen<OcrStatus>("ocr-install-status", ({ payload }) => { if (!disposed) setStatus(payload); });
    return () => { disposed = true; void statusListener.then((off) => off()); };
  }, []);
  async function openDownload() {
    setOpeningDownload(true); setError("");
    try { await nativeInvoke<void>("open_rapidocr_download"); }
    catch (error) { setError(String(error)); }
    finally { setOpeningDownload(false); }
  }
  async function install() {
    setError(""); setStatus((value) => ({ ...value, installing: true }));
    try { setStatus(await nativeInvoke<OcrStatus>("import_enhanced_ocr")); }
    catch (error) { setError(String(error)); setStatus((value) => ({ ...value, installing: false })); }
  }
  async function chooseWechatPath() {
    setChoosingPath(true); setError(""); setPathResult(""); setPathError("");
    try {
      const path = await nativeInvoke<string | null>("choose_wechat_ocr_path");
      if (path) { setWechatPath(path); pathEdited.current = true; }
    } catch (error) { setPathError(String(error)); }
    finally { setChoosingPath(false); }
  }
  async function saveWechatPath() {
    setSavingPath(true); setError(""); setPathResult(""); setPathError("");
    try {
      const value = await nativeInvoke<OcrStatus>("set_wechat_ocr_path", { path: wechatPath });
      if (value) {
        setStatus(value); setWechatPath(value.wechatPath ?? ""); pathEdited.current = false;
        setPathResult(value.wechatAvailable ? "已保存，微信 OCR 组件检测通过。" : "已恢复自动检测，未找到微信 OCR 组件。");
      }
    } catch (error) { setPathError(String(error)); }
    finally { setSavingPath(false); }
  }
  return <div className="ocr-settings">
    <div className="preference-setting-row ocr-engine-row">
      <div className="ocr-engine-label"><strong>微信 OCR</strong><span className={`ocr-status-badge${status.wechatAvailable ? " is-ready" : ""}`} role="status">{loading ? "检测中…" : status.wechatAvailable ? "已配置" : "未配置"}</span></div>
      <button className="secondary" type="button" aria-label="配置微信 OCR" aria-expanded={configOpen} aria-controls="wechat-ocr-config" onClick={() => setConfigOpen((value) => !value)}>{configOpen ? "收起配置" : "配置"}</button>
    </div>
    {configOpen && <div className="wechat-ocr-path" id="wechat-ocr-config">
        <label htmlFor="wechat-ocr-path">微信 4.x 程序或安装目录</label>
        <div className="wechat-ocr-path-controls">
          <div className="wechat-ocr-path-field">
          <input autoComplete="off" id="wechat-ocr-path" disabled={savingPath || choosingPath} value={wechatPath} onChange={(event) => { pathEdited.current = true; setPathResult(""); setPathError(""); setWechatPath(event.target.value); }} placeholder="例如 D:\\WeChat\\Weixin\\Weixin.exe" />
          <button className="wechat-ocr-browse" type="button" aria-label="选择微信程序路径" title="选择微信程序路径" disabled={savingPath || choosingPath} onClick={() => void chooseWechatPath()}><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="5" cy="12" r="1.7" /><circle cx="12" cy="12" r="1.7" /><circle cx="19" cy="12" r="1.7" /></svg></button>
          </div>
          <button className="secondary" type="button" disabled={savingPath || choosingPath || status.installing} onClick={() => void saveWechatPath()}>{savingPath ? "检测中…" : "保存并检测"}</button>
        </div>
        {pathError ? <p className="ocr-path-result is-error" role="alert">路径检查失败，请确认微信程序及 OCR 组件。{pathError}</p>
          : <p className={`ocr-path-result${pathResult ? (status.wechatAvailable ? " is-success" : " is-error") : ""}`} role={pathResult ? "status" : undefined}>{pathResult || "留空并保存，恢复自动检测。"}</p>}
    </div>}
    <div className="preference-setting-row ocr-engine-row">
      <div className="ocr-engine-label"><strong>RapidOCR</strong><span className={`ocr-status-badge${status.installed ? " is-ready" : ""}`} role="status">{loading ? "检测中…" : status.installed ? "已配置" : "未配置"}</span></div>
      <button className="secondary" type="button" aria-label="配置 RapidOCR" aria-expanded={rapidConfigOpen} aria-controls="rapid-ocr-config" onClick={() => setRapidConfigOpen((value) => !value)}>{rapidConfigOpen ? "收起配置" : "配置"}</button>
    </div>
    {rapidConfigOpen && <div className="wechat-ocr-path rapid-ocr-config" id="rapid-ocr-config">
      <div className="rapid-ocr-config-row"><a className="rapid-ocr-download-link" href="https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0" aria-disabled={loading || status.installing || openingDownload} onClick={(event) => { event.preventDefault(); if (!loading && !status.installing && !openingDownload) void openDownload(); }}>https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0</a><div className="ocr-settings-actions">
        <button className="secondary" type="button" disabled={loading || status.installing} onClick={() => void install()}>{status.installing ? "导入中…" : "导入"}</button>
      </div></div>
    </div>}
    {!loading && !status.wechatAvailable && !status.installed && !error && <p className="ocr-settings-warning" role="status">请配置微信路径或安装 RapidOCR，以启用截图翻译。</p>}
    {(error || status.wechatError) && <div className="ocr-settings-error" role="alert"><p>{error ? "操作失败，请查看详情后重试。" : status.installed ? "微信识别失败，已尝试使用 RapidOCR。" : "微信识别失败，请检查路径或安装 RapidOCR。"}</p><details><summary>错误详情</summary><p>{error || status.wechatError}</p></details></div>}
  </div>;
}
