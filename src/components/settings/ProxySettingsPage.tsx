import { useState } from "react";
import { nativeInvoke, type ProxyMode, type ProxyType } from "../../hooks/useUserPreferences";
import { InlineSelect } from "../sharedUI";

const PROXY_MODE_LABELS: Record<ProxyMode, string> = {
  disabled: "直连",
  system: "环境变量代理",
  custom: "自定义代理",
};

const PROXY_TYPE_LABELS: Record<ProxyType, string> = {
  http: "HTTP",
  https: "HTTPS",
  socks4: "SOCKS4",
  socks5: "SOCKS5",
};

type ProxySettingsPageProps = {
  proxyMode: ProxyMode;
  proxyType: ProxyType;
  proxyHost: string;
  proxyPort: string;
  proxyUsername: string;
  proxyPassword: string;
  proxyBypass: string;
  proxyTestUrl: string;
  setProxyMode: (value: ProxyMode) => void;
  setProxyType: (value: ProxyType) => void;
  setProxyHost: (value: string) => void;
  setProxyPort: (value: string) => void;
  setProxyUsername: (value: string) => void;
  setProxyPassword: (value: string) => void;
  setProxyBypass: (value: string) => void;
  setProxyTestUrl: (value: string) => void;
  flushPreferenceUpdates: () => Promise<void>;
};

export function ProxySettingsPage({
  proxyMode,
  proxyType,
  proxyHost,
  proxyPort,
  proxyUsername,
  proxyPassword,
  proxyBypass,
  proxyTestUrl,
  setProxyMode,
  setProxyType,
  setProxyHost,
  setProxyPort,
  setProxyUsername,
  setProxyPassword,
  setProxyBypass,
  setProxyTestUrl,
  flushPreferenceUpdates,
}: ProxySettingsPageProps) {
  const [proxyTestState, setProxyTestState] = useState<{ status: "idle" | "testing" | "success" | "error"; message: string }>({ status: "idle", message: "" });
  const proxyEnabled = proxyMode === "custom";
  const proxyActive = proxyMode !== "disabled";

  const testProxy = async () => {
    if (!proxyActive || !proxyTestUrl.trim()) return;
    setProxyTestState({ status: "testing", message: "正在测试代理连接…" });
    try {
      await flushPreferenceUpdates();
      const message = await nativeInvoke<string>("test_proxy_connection", { url: proxyTestUrl.trim() });
      setProxyTestState({ status: "success", message });
    } catch (error) {
      setProxyTestState({ status: "error", message: String(error) });
    }
  };

  return <div className="settings-page-view proxy-settings-page">
    <section className="proxy-settings-card" aria-labelledby="proxy-settings-title">
      <h2 id="proxy-settings-title">代理设置</h2>
      <div className="proxy-settings-rows">
        <div className="proxy-form-row"><span>连接方式</span><InlineSelect showCheck={false} ariaLabel="代理模式" value={PROXY_MODE_LABELS[proxyMode]} options={Object.values(PROXY_MODE_LABELS)} onChange={(label) => setProxyMode((Object.keys(PROXY_MODE_LABELS) as ProxyMode[]).find((mode) => PROXY_MODE_LABELS[mode] === label) ?? "disabled")} /></div>
        <div className="proxy-form-row"><span>代理类型</span><InlineSelect showCheck={false} ariaLabel="代理类型" value={PROXY_TYPE_LABELS[proxyType]} options={Object.values(PROXY_TYPE_LABELS)} disabled={!proxyEnabled} onChange={(label) => setProxyType((Object.keys(PROXY_TYPE_LABELS) as ProxyType[]).find((type) => PROXY_TYPE_LABELS[type] === label) ?? "http")} /></div>
        <label className="proxy-form-row"><span>服务器地址</span><input autoComplete="off" aria-label="服务器地址" value={proxyHost} disabled={!proxyEnabled} onChange={(event) => setProxyHost(event.target.value)} placeholder="127.0.0.1" spellCheck={false} /></label>
        <label className="proxy-form-row"><span>端口</span><input autoComplete="off" aria-label="端口" inputMode="numeric" value={proxyPort} disabled={!proxyEnabled} onChange={(event) => setProxyPort(event.target.value.replace(/\D/g, ""))} placeholder="7890" /></label>
        <label className="proxy-form-row"><span>用户名</span><input autoComplete="off" aria-label="代理用户名" value={proxyUsername} disabled={!proxyEnabled} onChange={(event) => setProxyUsername(event.target.value)} placeholder="可选" /></label>
        <label className="proxy-form-row"><span>密码</span><input aria-label="代理密码" type="password" value={proxyPassword} disabled={!proxyEnabled} onChange={(event) => setProxyPassword(event.target.value)} placeholder="可选" autoComplete="new-password" /></label>
        <label className="proxy-form-row"><span>代理绕过</span><textarea autoComplete="off" aria-label="代理绕过地址" value={proxyBypass} disabled={!proxyEnabled} onChange={(event) => setProxyBypass(event.target.value)} spellCheck={false} /></label>
        <p className="proxy-priority-note">{proxyMode === "custom" ? "适用于 Clash、Mihomo 等本地代理；常见配置为 HTTP、127.0.0.1、7890。" : proxyMode === "system" ? "使用 HTTP_PROXY、HTTPS_PROXY、ALL_PROXY 等系统环境代理设置。" : "所有模型请求直接连接，不使用 HTTP 代理。"}</p>
      </div>
    </section>
    <section className="proxy-test-panel" aria-label="代理连接测试">
      <label className="proxy-test-url"><span>连接测试</span><input autoComplete="off" aria-label="代理测试地址" value={proxyTestUrl} disabled={!proxyActive} onChange={(event) => setProxyTestUrl(event.target.value)} spellCheck={false} /></label>
      <button type="button" onClick={() => void testProxy()} disabled={!proxyActive || proxyTestState.status === "testing"}>{proxyTestState.status === "testing" ? "测试中…" : "测试"}</button>
      {proxyTestState.status !== "idle" && <p className={`proxy-test-result ${proxyTestState.status}`} role="status">{proxyTestState.message}</p>}
    </section>
  </div>;
}
