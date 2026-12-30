import { useState } from "react";
import { Loader2 } from "lucide-react";
import { nativeInvoke, type ProxyMode, type ProxyType } from "../../hooks/useUserPreferences";
import { InlineSelect } from "../sharedUI";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";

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
  const [proxyTestState, setProxyTestState] = useState<{ status: "idle" | "testing" | "success" | "error"; message: string }>({
    status: "idle",
    message: "",
  });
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

  return (
    <div className="settings-page-view proxy-settings-page mx-auto w-full max-w-[960px] space-y-6">
      <section className="space-y-2.5" aria-labelledby="proxy-settings-title">
        <header className="px-1">
          <h2 id="proxy-settings-title" className="text-xs font-medium tracking-[0.01em] text-muted-foreground">
            代理设置
          </h2>
        </header>
        <Card className="proxy-settings-card divide-y divide-border overflow-hidden">
          <div className="proxy-form-row flex min-h-[54px] flex-wrap items-center justify-between gap-3 px-4 py-3">
            <div className="min-w-0 flex-1 grid gap-0.5">
              <span className="text-[13px] font-medium text-foreground">连接方式</span>
              <p className="proxy-priority-note text-xs text-muted-foreground">
                {proxyMode === "custom"
                  ? "适用于 Clash、Mihomo 等本地代理（常见配置：HTTP · 127.0.0.1 · 7890）"
                  : proxyMode === "system"
                    ? "使用 HTTP_PROXY、HTTPS_PROXY、ALL_PROXY 等系统环境变量"
                    : "所有模型请求直接连接，不使用代理"}
              </p>
            </div>
            <InlineSelect
              showCheck={false}
              ariaLabel="代理模式"
              className="w-full shrink-0 @sm:w-[clamp(156px,26%,220px)]"
              value={PROXY_MODE_LABELS[proxyMode]}
              options={Object.values(PROXY_MODE_LABELS)}
              onChange={(label) =>
                setProxyMode(
                  (Object.keys(PROXY_MODE_LABELS) as ProxyMode[]).find((mode) => PROXY_MODE_LABELS[mode] === label) ??
                    "disabled",
                )
              }
            />
          </div>

          {proxyEnabled && (
            <div className="proxy-settings-rows space-y-4 bg-surface-subtle/50 p-4">
              <div className="grid grid-cols-1 gap-3 @lg:grid-cols-2">
                <div className="proxy-form-row grid min-w-0 gap-1.5">
                  <span className="text-xs font-medium text-muted-foreground">代理类型</span>
                  <InlineSelect
                    showCheck={false}
                    ariaLabel="代理类型"
                    className="w-full"
                    value={PROXY_TYPE_LABELS[proxyType]}
                    options={Object.values(PROXY_TYPE_LABELS)}
                    onChange={(label) =>
                      setProxyType(
                        (Object.keys(PROXY_TYPE_LABELS) as ProxyType[]).find((type) => PROXY_TYPE_LABELS[type] === label) ??
                          "http",
                      )
                    }
                  />
                </div>
                <div className="grid min-w-0 grid-cols-1 gap-2 @xs:grid-cols-[minmax(0,1fr)_96px]">
                  <label className="proxy-form-row grid min-w-0 gap-1.5">
                    <span className="text-xs font-medium text-muted-foreground">服务器地址</span>
                    <Input
                      autoComplete="off"
                      aria-label="服务器地址"
                      value={proxyHost}
                      onChange={(event) => setProxyHost(event.target.value)}
                      placeholder="127.0.0.1"
                      spellCheck={false}
                    />
                  </label>
                  <label className="proxy-form-row grid min-w-0 gap-1.5">
                    <span className="text-xs font-medium text-muted-foreground">端口</span>
                    <Input
                      autoComplete="off"
                      aria-label="端口"
                      inputMode="numeric"
                      className="tabular-nums"
                      value={proxyPort}
                      onChange={(event) => setProxyPort(event.target.value.replace(/\D/g, ""))}
                      placeholder="7890"
                    />
                  </label>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3 @lg:grid-cols-2">
                <label className="proxy-form-row grid min-w-0 gap-1.5">
                  <span className="text-xs font-medium text-muted-foreground">用户名</span>
                  <Input
                    autoComplete="off"
                    aria-label="代理用户名"
                    value={proxyUsername}
                    onChange={(event) => setProxyUsername(event.target.value)}
                    placeholder="可选"
                  />
                </label>

                <label className="proxy-form-row grid min-w-0 gap-1.5">
                  <span className="text-xs font-medium text-muted-foreground">密码</span>
                  <Input
                    aria-label="代理密码"
                    type="password"
                    value={proxyPassword}
                    onChange={(event) => setProxyPassword(event.target.value)}
                    placeholder="可选"
                    autoComplete="new-password"
                  />
                </label>
              </div>

              <label className="proxy-form-row grid gap-1.5">
                <span className="text-xs font-medium text-muted-foreground">代理绕过</span>
                <Textarea
                  autoComplete="off"
                  aria-label="代理绕过地址"
                  className="min-h-[68px] resize-none font-mono text-xs @2xl:min-h-[84px]"
                  value={proxyBypass}
                  onChange={(event) => setProxyBypass(event.target.value)}
                  spellCheck={false}
                />
              </label>
            </div>
          )}
        </Card>
      </section>

      {proxyActive && (
        <section className="space-y-2.5" aria-label="代理连接测试">
          <header className="px-1">
            <span className="text-xs font-medium tracking-[0.01em] text-muted-foreground">连接测试</span>
          </header>
          <Card className="proxy-test-panel space-y-3 p-4">
            <div className="flex flex-wrap items-center gap-2">
              <label className="proxy-test-url min-w-[200px] flex-1">
                <span className="sr-only">连接测试</span>
                <Input
                  autoComplete="off"
                  aria-label="代理测试地址"
                  value={proxyTestUrl}
                  onChange={(event) => setProxyTestUrl(event.target.value)}
                  spellCheck={false}
                />
              </label>
              <Button
                variant="outline"
                onClick={() => void testProxy()}
                disabled={proxyTestState.status === "testing"}
                className="shrink-0 font-normal"
              >
                {proxyTestState.status === "testing" ? (
                  <>
                    <Loader2 className="size-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
                    测试中…
                  </>
                ) : (
                  "测试"
                )}
              </Button>
            </div>
            {proxyTestState.status !== "idle" && (
              <p
                className={cn(
                  "proxy-test-result rounded-lg px-3 py-2 text-xs",
                  proxyTestState.status,
                  proxyTestState.status === "success" &&
                    "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300",
                  proxyTestState.status === "error" && "bg-destructive/10 text-destructive",
                  proxyTestState.status === "testing" && "bg-muted text-muted-foreground",
                )}
                role="status"
              >
                {proxyTestState.message}
              </p>
            )}
          </Card>
        </section>
      )}
    </div>
  );
}
