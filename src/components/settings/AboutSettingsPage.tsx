import appIcon from "../../../src-tauri/icons/tray-icon.svg";
import projectLicense from "../../../LICENSE?raw";
import providerNotices from "../../assets/providers/NOTICE.md?raw";
import uiNotices from "../../assets/ui/NOTICE.md?raw";
import { APP_VERSION, PROJECT_LINKS } from "../../lib/providerCatalog";
import { AboutIcon } from "../sharedUI";

// Render the local notices as document blocks; prose reflows with window width.
function LegalNotice({ text }: { text: string }) {
  const blocks = text.replace(/\r\n?/g, "\n").trim().split(/\n{2,}/);
  const inline = (value: string) => value.split(/(`[^`]+`)/g).map((part, index) =>
    part.startsWith("`") ? <code key={index}>{part.slice(1, -1)}</code> : part);
  return <>{blocks.map((block, index) => {
    if (block.startsWith("# ")) return <h3 key={index}>{block.slice(2)}</h3>;
    if (block === "MIT License") return <h4 key={index}>{block}</h4>;
    if (block.startsWith("- ")) return <ul key={index}>{block.split("\n").map((item, itemIndex) =>
      <li key={itemIndex}>{inline(item.replace(/^- /, ""))}</li>)}</ul>;
    return <p key={index}>{inline(block.replace(/\n/g, " "))}</p>;
  })}</>;
}

export function AboutSettingsPage() {
  return <div className="settings-page-view about-page">
    <header className="about-brand"><img src={appIcon} alt="" /><div><h2>Duuink</h2><p>轻量、快速的 Windows 桌面翻译工具</p></div></header>
    <div className="about-info-list" aria-label="软件信息">
      <div className="about-info-row"><span className="about-link-icon" aria-hidden="true"><AboutIcon name="version" /></span><strong>版本</strong><span className="about-info-value">v{APP_VERSION} · 开发预览版</span></div>
      {PROJECT_LINKS.map((link) => <div className="about-info-row" key={link.id}><span className="about-link-icon" aria-hidden="true"><AboutIcon name={link.id === "repository" ? "github" : "issues"} /></span><strong>{link.title}</strong><a className="about-link-action" href={link.url} target="_blank" rel="noreferrer">{link.url}</a></div>)}
    </div>
    <details className="about-licenses">
      <summary>开源许可与第三方声明</summary>
      <div className="about-license-content" role="region" aria-label="开源许可与第三方声明正文" tabIndex={0}>
        <section className="about-license-section"><h3>项目许可证</h3><LegalNotice text={projectLicense} /></section>
        <section className="about-license-section"><LegalNotice text={providerNotices} /></section>
        <section className="about-license-section"><LegalNotice text={uiNotices} /></section>
      </div>
    </details>
  </div>;
}
