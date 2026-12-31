# Duuink UI 设计与开发规范 (`ui_design.md`)

> 本文档是 Duuink 桌面端前端界面的**唯一视觉与组件规范来源**。所有界面修改与新增组件必须严格遵循本文档，确保长期维持 **OpenAI Codex（macOS 端）极简克制桌面美学**。

---

## 1. 设计理念与核心原则

- **风格定位**：**温润淡奶白、三层纸感、克制耐看**（参考 Claude Desktop / Craft / macOS 暖纸美学，告别刺眼惨白）。
- **六条铁律**：
  1. **极浅淡奶白底座，冷暖统一**：浅色采用极轻透的淡奶白色阶（画布 `#FBFAF8` / 窗口底 `#FDFCFA` / 侧边栏 `#F7F6F3` / 卡片 `#FFFEFD` / 暖墨 `#1E1C1A`），只保留恰到好处的一丝暖意，不发黄不厚重；深色对应克制的微暖炭黑（`#141312` / `#171615` / `#191816` / `#1E1D1B` / `#F3F1ED`）。
  2. **克制的暖色点缀**：侧边栏选中态、供应商列表选中态、工具栏图标与次级按钮使用轻盈中性暖灰；主操作按钮浅色用深暖炭 `#23201D`、深色用暖象牙白 `#F2EFE9`。柔和暖橘（`--brand-accent`：`#CF7D4B` / `#DC8E5E`）仅用于开关开启态、焦点柔光环与文字选区等极克制的微点缀，绝不喧宾夺主。
  3. **三层中性表面与微深度**：弃用重阴影和卡片套娃，改用三层中性灰表面层级（顶栏/导航 `--sidebar` → 画布 `--canvas` → 主卡片 `--card` + 内嵌子区 `--surface-subtle`），配合 `1px` 发丝线与极克制控件微抬升（`--shadow-card` / `--shadow-control`，深色模式辅以顶部 `1px` 高光线），浮层（Popover / Dialog）使用半透明毛玻璃（`backdrop-blur-md` + `--shadow-float`）。
  4. **消灭浏览器默认破绽**：全局启用无上下箭头的 `6px` 细滚动条（仅悬停显露），并在设置页及主要可滚动容器预留右侧滚动条槽位（`scrollbar-gutter: stable`）防止内容溢出时发生横向抖动；所有 `textarea` 强制 `resize: none`、禁止原始字符 `▼` 与虚线框（`border-dashed`）、消除双层滚动条。
  5. **内容层级分明**：悬浮翻译窗顶栏仅保留左上角品牌图标（无文字），顶栏、原文区与外层画布统一为 `bg-canvas` 融为一体且无顶栏分割线；主内容滚动区启用 `scrollbar-gutter: stable both-edges` 在保留右侧滚动条槽位的同时使左右外边距严格对称，并采用「共享阅读轴线 + 卡片外扩（Outdented Card）」对齐规范（原文文字、模型标题与译文文字严格对齐于距窗边 `25px` 的同一垂直阅读轴线，分割线与卡片外框向外对称托出至距窗边 `12px`）；当原文超过 3 行时采用纯 CSS 行数截断（`-webkit-line-clamp: 3`，无半行裁切、无渐变遮字、全字号 12–20px 表现一致）并在发丝线中轴嵌入 `32×18px` 纯箭头轻触感折叠胶囊；每张译文卡片为纯 `bg-card` 一体化纸面，模型名称栏置顶且与译文同底无内分割线，多模型之间以舒适留白区隔，原文与译文采用加深的高对比暖墨色阶（`--source-ink` / `--translation-ink`）。
  6. **无障碍与键盘友好**：全站图标按钮配 `aria-label` 与 Tooltip，弹窗具备焦点管理与 `Esc` 关闭，保留现有 ARIA / DOM 测试契约。

---

## 2. 技术栈与文件结构

- **样式层**：Tailwind CSS v4（`@tailwindcss/vite`）+ `tw-animate-css`（CSS-first `@theme inline`，无 `tailwind.config.js`）。
- **组件原语**：shadcn/ui（`new-york` 风格）+ Radix UI Primitives（`@radix-ui/react-dialog`、`@radix-ui/react-popover`、`@radix-ui/react-tooltip`、`@radix-ui/react-separator`、`@radix-ui/react-slot`）。
- **图标体系**：全站锁死唯一一套图标库 **`lucide-react`**，统一 `15px–16px` 尺寸、`strokeWidth={1.5}`、中性灰 `text-muted-foreground hover:text-foreground`。
- **窗口样式隔离**：
  - 标准窗口（`main`、`settings`、`add-provider`）：统一加载 `src/styles/globals.css`。
  - 划词悬浮窗（`selection-float`，`32×32` 透明小窗）：保持独立轻量 `src/styles/SelectionFloat.css`。

---

## 3. Design Tokens（纯中性灰与微点缀色）

主题通过 `document.documentElement.dataset.theme`（`"light" | "dark"`）驱动。

| Token | 浅色模式（微光淡奶白） | 深色模式（微暖炭黑） | 用途 |
| --- | --- | --- | --- |
| `--background` | `#fdfcfa` | `#171615` | 窗口底层画布（**必须与 `src-tauri/src/desktop/native_frame.rs` 同步**） |
| `--canvas` | `#fbfaf8` | `#141312` | 设置中心与添加供应商页工作区底色（极轻奶白，清爽不厚重） |
| `--sidebar` | `#f7f6f3` | `#191816` | 顶栏与一级导航栏 |
| `--surface-subtle` | `#f9f8f5` | `#161514` | 供应商二级列表栏、展开配置抽屉与内嵌子容器 |
| `--card` | `#fffefd` | `#1e1d1b` | 主卡片容器（极轻奶白纸面 + `--shadow-card`） |
| `--popover` | `rgba(255, 254, 253, 0.97)` | `rgba(33, 31, 29, 0.96)` | 下拉浮层、右键菜单、Dialog（配 `backdrop-blur-md`） |
| `--muted` | `#f4f2ee` | `#252320` | 分段器底槽、次级徽章底色 |
| `--border` | `rgba(50, 44, 36, 0.075)` | `rgba(255, 248, 240, 0.08)` | 全站 1px 柔和暖灰发丝分割线 |
| `--border-strong` | `rgba(50, 44, 36, 0.14)` | `rgba(255, 248, 240, 0.145)` | 控件悬停边界与键帽描边 |
| `--input` | `rgba(50, 44, 36, 0.125)` | `rgba(255, 248, 240, 0.13)` | 控件描边（聚焦态配合柔和暖色光环） |
| `--foreground` | `#1f1d1a` | `#f3f1ed` | 主文案与标题 |
| `--muted-foreground` | `#706b64` | `#9a958e` | 次级文案、分组标题、工具图标 |
| `--primary` | `#23201d` | `#f2efe9` | 主 CTA 按钮背景 |
| `--primary-soft` | `rgba(50, 44, 36, 0.055)` | `rgba(255, 248, 240, 0.08)` | 列表项选中底色 |
| `--brand-accent` | `#cf7d4b` | `#dc8e5e` | 柔和暖橘微点缀（仅用于 `Switch` 开启态等） |

---

## 4. 尺寸、同心圆角、排版与细节标尺

- **标题栏高度**：`44px`（`h-11`），左侧 `18px` 轻量化 Logo + `13.5px font-semibold` 标题；右侧全中性灰 `28×28px`（`rounded-[7px]`）图标按钮，统一配 Radix `ActionTooltip`。
- **同心圆角与控件标尺**：
  - 弹窗（`Dialog`）：`16px`（`rounded-2xl`）；主卡片（`Card`）与浮层菜单（`Popover`）：`12px`（`rounded-xl`）；嵌套提示条：`10px`（`rounded-[10px]`）。
  - `Input` / `InlineSelect` / `ModelPicker` / `FontSizeStepper` / 默认 `Button`：`34px`（`h-[34px]`），圆角 `8px`（`rounded-lg`），输入框带轻微内凹阴影（`--shadow-input-inset`），按钮与选择器带悬停微抬升（`--shadow-control-hover`）与 `active:scale-[0.975]` 触感回弹。
  - 小按钮（`size="sm"`）：`28px`（`h-7`），圆角 `7px`（`rounded-[7px]`）。
  - `SegmentedControl`：外槽 `10px` + `3px` 内边距 + GPU 平滑滑动指示胶囊（`rounded-[7px]`），支持 `ArrowLeft/Right/Home/End` 方向键切换。
  - `FontSizeStepper`：横向人体工学步进器（`−` / 数值 + 底部比例进度线 / `+`），左右按钮为独立 `28×28px` 触控热区，支持键盘方向键/Home/End。
  - `Switch` 开关：`36×20px`（轨道 `w-9 h-5` 内凹阴影，圆点 `16×16px` 按压弹性微拉伸）；`Badge` 统一胶囊圆角 `rounded-full`。
  - `ShortcutSettings` 快捷键录制：立体 `<kbd>` 键帽 + 点击进入暖橘脉冲录制胶囊（"按下快捷键…"、`Esc` 取消）+ 重置旋转微动效。
  - `ApiKeyInput` / 搜索框 / `AvailableModelsDialog`：等宽显示密钥并支持一键清空；可用模型弹窗与多模型 `ModelPicker`（≥6 项）内置即时搜索过滤。
  - 下拉菜单与模型选择器统一基于 `@radix-ui/react-popover` 渲染，支持选中勾标、键盘导航与首字母/关键字快速定位。
- **设置页内容密度与自适应布局**：
  - 侧边栏与供应商列表列宽随窗口宽度平滑缩放（`clamp(...)` + `@container` 容器查询），主体内容区在 `max-w-[960px]` 范围内自适应铺展；字号设置以及供应商的 API Key / API 地址始终保持上下两行单列排布，宽屏时仅多模型列表（≥ 4 项）与代理成对字段切换为双列网格，窄屏时自动回退为单列并允许控件换行，避免裁切或大面积留白。
  - 分组标题统一 `12px font-medium text-muted-foreground`；单行设置项 `min-h-[46px]`。
  - 字号预览紧贴左侧标签下方左对齐并实时反映当前字号；快捷键展示为紧凑独立 `<kbd>` 键帽；代理选「直连」时隐藏无用的自定义代理参数与测试面板。
- **排版字体栈**：内置拉丁变体字体 `"Source Sans 3"`，中文按 `"PingFang SC", "HarmonyOS Sans SC", "MiSans", "Noto Sans SC", "Segoe UI", "Microsoft YaHei", sans-serif` 依次回退；所有数字/端口/字号/延迟启用 `tabular-nums`；中文与中英混排（`lang="zh-CN"`）采用书刊两端对齐（`text-align: justify` + `text-align-last: left` + `text-justify: auto` + `text-wrap: pretty`），英文窄栏（`lang="en-US"`）采用均匀词距左对齐 + `text-wrap: pretty` + `hyphens: auto`（`hyphenate-limit-chars: 8 3 3`）杜绝大空白河川，并对超长域名/URL/路径注入零字符占位的 `<wbr />` 软断点且不污染剪贴板复制。

---

## 5. 各窗口布局与自由缩放规范

所有标准窗口（`main`、`settings`、`add-provider`）均支持原生 8 方向自由缩放（`WindowResizeHandles` + Tauri `startResizeDragging`），并保留用户拖拽调整后的尺寸（超出显示器工作区时自动钳制）。

| 窗口 | 初始尺寸 | 最小尺寸 | 布局要点 |
| --- | --- | --- | --- |
| `main`（翻译结果） | 宽度 `460`，高度按内容智能计算（`220–460`，随流式翻译自动向下延伸至屏幕底部后出现滚动条；多模型译文均完整展开不折叠，并发流式输出时视口仅跟随首个模型的最新输出，完成后可自行向下滚动查看其余模型） | `360×220` | 透明宿主 + `20px` 抗锯齿大圆角悬浮窗壳 + 柔和自定义外阴影；点击划词悬浮按钮时自动避让屏幕左右边缘（右缘自动向左展开，左缘向右展开）；顶栏仅保留品牌图标，顶栏/原文/外层统一 `bg-canvas` 融为一体；原文与译文共享 `25px` 垂直阅读轴线，下方为外扩至 `12px` 边距的同心 `11px` 圆角纯 `bg-card` 一体化模型译文卡片 |
| `main`（快速翻译） | `460×480`（可视 `440×460`） | `360×300` | 一体化 Codex Composer：`20px` 悬浮窗壳 + 同心 `11px` 输入卡片 + 集成底栏（轻量幽灵 `ModelPicker` + 字符数 + `Ctrl+Enter` + 深炭黑「翻译」按钮） |
| `settings`（设置中心） | `960×680` | `640×480` | 支持右上角最大化/还原与标题栏双击最大化；供应商页为自适应三栏平铺（侧边栏 `#F7F7F8` \| 1px线 \| 列表 `#FFFFFF` \| 1px线 \| 详情 `#FFFFFF`）；其余页基于 `@container` 容器查询在 `max-w-[960px]` 内自适应响应 |
| `add-provider`（添加供应商） | `560×560` | `460×460` | 极简扁平表单 + 底部固定操作栏 |
| `selection-float`（划词悬浮） | `32×32` | 固定不可缩放 | 独立 `SelectionFloat.css` 透明小窗 |

---

## 6. 测试与可访问性契约

1. `Switch` 底层保留 `<input type="checkbox" className="peer sr-only" />`，兼容 `role="checkbox"` 与 `toBeChecked()`。
2. `InlineSelect` 保留 `role="combobox"`、`role="listbox"`、`role="option"`、`aria-selected` 与完整键盘导航。
3. 快捷键键帽内部无多余空白文本节点，保证按钮 `textContent` 精确等于 `Alt+Q` / `Alt+T` / `Alt+O`。
4. 译文复制按钮使用 `aria-label="复制 {vendor} 的 {model} 译文"`，点击后 1.5s 内切换为 `aria-label="已复制译文"`。
