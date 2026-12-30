import { Info, Minus } from "lucide-react";
import { nativeInvoke, useUserPreferences } from "../hooks/useUserPreferences";
import { useEffect, useRef, useState } from "react";
import { type ProviderDraft, GENERIC_PROVIDERS, uniqueModels, withCustomProviderIdentity } from "../lib/providerCatalog";
import { ProviderIcon, Icon, AvailableModelsDialog, ApiKeyInput } from "../components/sharedUI";
import { useWindowDrag } from "../hooks/useWindowDrag";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ActionTooltip, TooltipProvider } from "@/components/ui/tooltip";

export function AddProviderWindow() {
  useUserPreferences();
  const { beginWindowDrag } = useWindowDrag();
  const provider = GENERIC_PROVIDERS[0];
  const [draft, setDraft] = useState<ProviderDraft>(() => ({
    vendorName: "",
    apiKey: "",
    baseUrl: provider.baseUrl,
    model: "",
    models: [],
    saved: false,
  }));
  const [notice, setNotice] = useState("");
  const [saving, setSaving] = useState(false);
  const [fetchedModels, setFetchedModels] = useState<string[]>([]);
  const [fetchingModels, setFetchingModels] = useState(false);
  const [modelDialogOpen, setModelDialogOpen] = useState(false);
  const [modelFetchError, setModelFetchError] = useState("");
  const modelDialogCloseRef = useRef<HTMLButtonElement>(null);
  const modelFetchButtonRef = useRef<HTMLButtonElement>(null);
  const dialogProvider = withCustomProviderIdentity(provider, draft.vendorName);

  useEffect(() => {
    void nativeInvoke("add_provider_window_ready").catch((error) => setNotice(String(error)));
  }, []);

  function updateDraft(field: keyof ProviderDraft, value: string) {
    setDraft((current) => ({ ...current, [field]: value }));
  }

  function returnToSettings() {
    void nativeInvoke("return_to_settings_window").catch((error) => setNotice(String(error)));
  }

  function closeModelDialog() {
    setModelDialogOpen(false);
  }

  function toggleFetchedModel(model: string) {
    setDraft((current) => {
      const currentModels = uniqueModels(current.models);
      const models = currentModels.includes(model)
        ? currentModels.filter((item) => item !== model)
        : [...currentModels, model];
      return { ...current, model: models[0] ?? "", models };
    });
  }

  function updateModel(index: number, value: string) {
    setDraft((current) => {
      const models = current.models.length ? [...current.models] : [current.model];
      models[index] = value;
      return { ...current, model: models[0] ?? "", models };
    });
  }

  function removeModel(index: number) {
    setDraft((current) => {
      const models = current.models.filter((_, modelIndex) => modelIndex !== index);
      return { ...current, model: models[0] ?? "", models };
    });
  }

  async function fetchModels() {
    if (!draft.baseUrl.trim()) {
      setNotice("请先填写 API 地址");
      return;
    }
    setModelDialogOpen(true);
    setFetchingModels(true);
    setModelFetchError("");
    setNotice("");
    try {
      const models = await nativeInvoke<string[]>("fetch_provider_models", {
        provider: provider.id,
        apiKey: draft.apiKey,
        baseUrl: draft.baseUrl,
        useStoredKey: false,
      });
      setFetchedModels(uniqueModels(models));
    } catch (error) {
      setModelFetchError(String(error).replace(provider.id, dialogProvider.vendor));
    } finally {
      setFetchingModels(false);
    }
  }

  async function addProvider() {
    const configuredModels = uniqueModels(draft.models.length ? draft.models : [draft.model]);
    if (!draft.vendorName.trim()) {
      setNotice("请填写供应商名称。");
      return;
    }
    if (!draft.apiKey.trim()) {
      setNotice("请填写 API Key。");
      return;
    }
    if (!draft.baseUrl.trim() || !configuredModels.length) {
      setNotice("请填写 Base URL 和模型名称。");
      return;
    }
    setSaving(true);
    setNotice("");
    try {
      await nativeInvoke("create_custom_provider", {
        vendorName: draft.vendorName,
        apiKey: draft.apiKey,
        baseUrl: draft.baseUrl,
        model: configuredModels[0],
        models: configuredModels,
      });
      await nativeInvoke("return_to_settings_window");
    } catch (error) {
      setNotice(String(error));
    } finally {
      setSaving(false);
    }
  }

  return (
    <TooltipProvider delayDuration={280}>
      <main className="app-shell add-provider-window-shell flex h-full w-full flex-col overflow-hidden bg-canvas text-foreground">
        <section className="settings-add-provider-page flex h-full flex-col" aria-labelledby="add-provider-title">
          <div
            className="add-provider-titlebar flex h-11 shrink-0 select-none items-center justify-between border-b border-border bg-sidebar px-4"
            onMouseDown={beginWindowDrag}
          >
            <h1 id="add-provider-title" className="text-[13.5px] font-semibold tracking-tight text-foreground">
              添加自定义供应商
            </h1>
            <ActionTooltip label="关闭">
              <button
                type="button"
                className="titlebar-icon-button titlebar-close add-provider-window-close inline-grid size-7 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-destructive/10 hover:text-destructive active:scale-[0.94]"
                onClick={returnToSettings}
                aria-label="关闭添加自定义供应商"
              >
                <Icon name="close" />
              </button>
            </ActionTooltip>
          </div>

          <div className="add-provider-content flex min-h-0 flex-1 flex-col">
            <div className="add-provider-scroll flex-1 space-y-4 overflow-y-auto px-5 py-5">
              <div className="add-provider-protocol flex items-start gap-2.5 rounded-xl border border-border bg-surface-subtle px-3.5 py-3">
                <Info className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" strokeWidth={1.5} aria-hidden="true" />
                <div className="grid gap-0.5">
                  <strong className="text-[12.5px] font-medium text-foreground">OpenAI 兼容接口</strong>
                  <small className="text-xs text-muted-foreground">适用于支持 Chat Completions 协议的模型服务</small>
                </div>
              </div>

              <Card className="add-provider-form space-y-4 p-4">
              <div className="add-provider-field grid gap-1.5">
                <label htmlFor="add-provider-name" className="text-xs font-medium text-muted-foreground">
                  供应商名称
                </label>
                <Input
                  autoComplete="off"
                  id="add-provider-name"
                  value={draft.vendorName}
                  onChange={(event) => updateDraft("vendorName", event.target.value)}
                  placeholder="供应商名称"
                  required
                />
              </div>

              <div className="add-provider-field grid gap-1.5">
                <label htmlFor="add-provider-api-key" className="text-xs font-medium text-muted-foreground">
                  API Key
                </label>
                <ApiKeyInput
                  id="add-provider-api-key"
                  value={draft.apiKey}
                  onChange={(value) => updateDraft("apiKey", value)}
                  required
                />
              </div>

              <div className="add-provider-field grid gap-1.5">
                <label htmlFor="add-provider-base-url" className="text-xs font-medium text-muted-foreground">
                  API 地址
                </label>
                <Input
                  autoComplete="off"
                  id="add-provider-base-url"
                  value={draft.baseUrl}
                  onChange={(event) => updateDraft("baseUrl", event.target.value)}
                  spellCheck={false}
                  placeholder="填写服务地址或完整的 /chat/completions 地址"
                />
              </div>

              <div className="add-provider-field grid gap-1.5">
                <div className="add-provider-model-label flex items-center justify-between gap-2">
                  <label htmlFor="add-provider-model" className="text-xs font-medium text-muted-foreground">
                    模型名称
                  </label>
                  <Button
                    ref={modelFetchButtonRef}
                    variant="outline"
                    size="sm"
                    className="add-provider-fetch h-7 px-2.5 text-xs font-normal"
                    onClick={() => void fetchModels()}
                    disabled={fetchingModels || !draft.baseUrl.trim()}
                    aria-busy={fetchingModels}
                  >
                    {fetchingModels ? "获取中…" : "获取模型"}
                  </Button>
                </div>
                <div className="add-provider-model-list grid gap-2">
                  {(draft.models.length ? draft.models : [draft.model]).map((model, index) => (
                    <div className="add-provider-model-row flex items-center gap-2" key={index}>
                      <ProviderIcon provider={dialogProvider} size="xs" />
                      <Input
                        autoComplete="off"
                        id={index === 0 ? "add-provider-model" : undefined}
                        aria-label={index === 0 ? undefined : `模型名称 ${index + 1}`}
                        value={model}
                        onChange={(event) => updateModel(index, event.target.value)}
                        spellCheck={false}
                        placeholder={index === 0 ? "可手动输入，也可点击获取模型" : undefined}
                      />
                      {draft.models.length > 0 && (
                        <Button
                          variant="ghost"
                          size="icon"
                          className="shrink-0 hover:bg-destructive/10 hover:text-destructive"
                          onClick={() => removeModel(index)}
                          aria-label={model ? `移除模型 ${model}` : "移除模型"}
                          title="移除模型"
                        >
                          <Minus className="size-3.5" strokeWidth={1.6} />
                        </Button>
                      )}
                    </div>
                  ))}
                </div>
              </div>
              </Card>

              {notice && (
                <p
                  className="notice add-provider-notice rounded-[10px] border border-destructive/20 bg-destructive/8 px-3.5 py-2.5 text-xs text-destructive"
                  role="status"
                >
                  {notice}
                </p>
              )}
            </div>

            <div className="add-provider-actions flex shrink-0 items-center justify-end gap-2 border-t border-border bg-sidebar px-5 py-3.5">
              <Button variant="outline" className="secondary font-normal" onClick={returnToSettings}>
                取消
              </Button>
              <Button className="primary" onClick={() => void addProvider()} disabled={saving}>
                {saving ? "添加中…" : "添加接口"}
              </Button>
            </div>
          </div>

          {modelDialogOpen && (
            <AvailableModelsDialog
              provider={dialogProvider}
              models={fetchedModels}
              selectedModels={uniqueModels(draft.models)}
              isLoading={fetchingModels}
              fetchError={modelFetchError}
              closeButtonRef={modelDialogCloseRef}
              restoreFocusRef={modelFetchButtonRef}
              onToggle={toggleFetchedModel}
              onClose={closeModelDialog}
              onRetry={() => void fetchModels()}
            />
          )}
        </section>
      </main>
    </TooltipProvider>
  );
}
