import { ChevronRight, ExternalLink } from "lucide-react";
import appIcon from "../../../src-tauri/icons/tray-icon.svg";
import projectLicense from "../../../LICENSE?raw";
import providerNotices from "../../assets/providers/NOTICE.md?raw";
import uiNotices from "../../assets/ui/NOTICE.md?raw";
import { APP_VERSION, PROJECT_LINKS } from "../../lib/providerCatalog";
import { AboutIcon } from "../sharedUI";
import { Card } from "@/components/ui/card";

// Render the local notices as document blocks; prose reflows with window width.
function LegalNotice({ text }: { text: string }) {
  const blocks = text.replace(/\r\n?/g, "\n").trim().split(/\n{2,}/);
  const inline = (value: string) =>
    value.split(/(`[^`]+`)/g).map((part, index) =>
      part.startsWith("`") ? (
        <code key={index} className="rounded bg-muted px-1 py-0.5 font-mono text-[11px] text-foreground">
          {part.slice(1, -1)}
        </code>
      ) : (
        part
      ),
    );
  return (
    <>
      {blocks.map((block, index) => {
        if (block.startsWith("# "))
          return (
            <h3 key={index} className="text-[12.5px] font-medium text-foreground">
              {block.slice(2)}
            </h3>
          );
        if (block === "MIT License")
          return (
            <h4 key={index} className="text-xs font-medium text-foreground">
              {block}
            </h4>
          );
        if (block.startsWith("- "))
          return (
            <ul key={index} className="list-disc space-y-1 pl-4 text-xs leading-relaxed text-muted-foreground">
              {block.split("\n").map((item, itemIndex) => (
                <li key={itemIndex}>{inline(item.replace(/^- /, ""))}</li>
              ))}
            </ul>
          );
        return (
          <p key={index} className="text-xs leading-relaxed text-muted-foreground">
            {inline(block.replace(/\n/g, " "))}
          </p>
        );
      })}
    </>
  );
}

export function AboutSettingsPage() {
  return (
    <div className="settings-page-view about-page mx-auto w-full max-w-[960px] space-y-6">
      <header className="about-brand flex items-center gap-4 px-1 py-1">
        <span className="inline-grid size-13 shrink-0 place-items-center rounded-2xl border border-border bg-card shadow-[var(--shadow-card)]">
          <img
            src={appIcon}
            alt=""
            className="size-8 object-contain"
          />
        </span>
        <div className="min-w-0 grid gap-0.5">
          <h2 className="text-[17px] font-semibold tracking-tight text-foreground">Duuink</h2>
          <p className="text-xs text-muted-foreground">轻量、快速的 Windows 桌面翻译工具</p>
        </div>
      </header>

      <Card className="about-info-list divide-y divide-border overflow-hidden" aria-label="软件信息">
        <div className="about-info-row flex min-h-[48px] flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
          <span className="about-link-icon shrink-0 text-muted-foreground" aria-hidden="true">
            <AboutIcon name="version" />
          </span>
          <strong className="shrink-0 text-[13px] font-medium text-foreground">版本</strong>
          <span className="about-info-value ml-auto text-xs tabular-nums text-muted-foreground">
            v{APP_VERSION} · 开发预览版
          </span>
        </div>
        {PROJECT_LINKS.map((link) => (
          <div className="about-info-row flex min-h-[48px] flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5" key={link.id}>
            <span className="about-link-icon shrink-0 text-muted-foreground" aria-hidden="true">
              <AboutIcon name={link.id === "repository" ? "github" : "issues"} />
            </span>
            <strong className="shrink-0 text-[13px] font-medium text-foreground">{link.title}</strong>
            <a
              className="about-link-action ml-auto inline-flex max-w-full min-w-0 items-center gap-1 text-xs text-muted-foreground underline decoration-border underline-offset-4 transition-colors hover:text-foreground hover:decoration-foreground/40"
              href={link.url}
              target="_blank"
              rel="noreferrer"
            >
              <span className="truncate">{link.url}</span>
              <ExternalLink className="size-3 shrink-0 opacity-60" strokeWidth={1.5} aria-hidden="true" />
            </a>
          </div>
        ))}
      </Card>

      <Card className="overflow-hidden">
        <details className="about-licenses group">
          <summary className="flex min-h-[48px] cursor-pointer list-none select-none items-center justify-between px-4 py-2.5 text-[13px] font-medium text-foreground transition-colors hover:bg-accent/60 [&::-webkit-details-marker]:hidden">
            <span>开源许可与第三方声明</span>
            <ChevronRight
              className="size-3.5 text-muted-foreground transition-transform duration-150 group-open:rotate-90"
              strokeWidth={1.5}
              aria-hidden="true"
            />
          </summary>
          <div
            className="about-license-content space-y-4 border-t border-border bg-surface-subtle/80 p-4 focus-visible:outline-none @md:p-5"
            role="region"
            aria-label="开源许可与第三方声明正文"
            tabIndex={0}
          >
            <section className="about-license-section space-y-2">
              <h3 className="text-[12.5px] font-medium text-foreground">项目许可证</h3>
              <LegalNotice text={projectLicense} />
            </section>
            <section className="about-license-section space-y-2 border-t border-border pt-3">
              <LegalNotice text={providerNotices} />
            </section>
            <section className="about-license-section space-y-2 border-t border-border pt-3">
              <LegalNotice text={uiNotices} />
            </section>
          </div>
        </details>
      </Card>
    </div>
  );
}
