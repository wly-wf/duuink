# AI Translate

面向 Windows 11 的开源桌面 AI 翻译工具。选中文本后点击悬浮按钮，即可查看多个模型的翻译结果；也可以手动输入文本，使用快速翻译。

基于 **Tauri 2 · Rust · React 19 · TypeScript** 构建，支持自备 API Key 和 OpenAI 兼容接口。

> Windows 安装版（NSIS `*-setup.exe`）在 [Releases](https://github.com/wly-wf/ai_translate/releases) 发布。本项目不提供 API Key 或免费模型额度。

## 功能

- **划词翻译**：选中文本后显示悬浮按钮，点击发起翻译，可通过托盘菜单开关。
- **截图翻译**：点击标题栏的框选按钮，或托盘右键选择「截图翻译」，拖动框选后松开鼠标，本地 OCR 识别并交给已启用的模型翻译。Esc / 右键取消；支持多屏及不同缩放比例，识别后可分别切换各模型的翻译方向。
- **多模型对照**：同时启用多个供应商和模型，各模型完成后独立展示结果，最多并发请求 4 个模型。
- **快速翻译**：按 Alt+Q 打开，手动输入文本，并可设置默认模型；可在“设置 → 快捷键”中修改组合键或恢复默认。
- **翻译方向**：默认智能中英互译；明显以中文为主时译为英文，英文或难以判断的混合内容译为中文。可在“设置 → 偏好设置”选择始终译成中文或英文。模型卡片右上角的“文 / A”翻译图标仅切换该模型的方向并使用原文重译，其他模型的方向和结果保持不变。悬停查看当前方向；刷新沿用该模型的目标语言，新任务仍按默认方向翻译。
- **供应商管理**：配置密钥、接口地址和模型，支持获取模型列表、测试连接、启停与排序。
- **自定义接口**：添加多个 OpenAI 兼容供应商，独立管理配置。
- **外观与网络**：浅色、深色及跟随系统主题，主题色、字号、置顶、开机启动和代理设置。
- **字体选择**：自动扫描 Windows 已安装字体，支持搜索、预览，原文和译文可分别选择字体或恢复默认。需要更多字体时，先在 Windows 中安装，再重新打开字体选择页面。
- **划词快捷键**：在其他程序中选中文本后，按 Alt+T 翻译；可在“设置 → 快捷键”中修改组合键或恢复默认。
- **本地凭据存储**：API Key 通过 Windows Credential Manager 保存，不写入项目文件或浏览器本地存储。

## 支持的服务

| 类型 | 供应商 / 协议 |
| --- | --- |
| 内置供应商 | DeepSeek、Xiaomi MiMo、阿里云百炼、智谱开放平台、Moonshot |
| 自定义供应商 | 兼容 OpenAI Chat Completions 协议的服务 |

需要自行准备服务商的 API Key，接口调用费用由对应服务商收取。Gemini、Claude 原生协议目前未接入；如需使用，需通过兼容网关。

## 获取与使用

应用依赖 Microsoft Edge WebView2 Runtime。Windows 11 通常已包含该组件；如果系统缺失，安装程序会自动引导安装 [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)。

从 Releases 下载 Windows x64 安装包（`AI Translate_<版本>_x64-setup.exe`），按向导安装即可（默认仅当前用户安装，无需管理员权限）。程序启动后常驻系统托盘；左键点击托盘图标打开快速翻译，右键点击进入设置或退出。覆盖安装新版本会自动关闭后台进程并保留已保存的配置、凭据与 OCR 组件；卸载时会自动清理开机自启项，勾选“删除应用数据”还会同时清理本地缓存、RapidOCR 组件及 Windows 凭据管理器中的本应用凭据。

首次使用：

1. 通过托盘右键菜单打开「设置」，进入「供应商」。
2. 选择内置供应商，或点击「添加自定义供应商」。填写 API Key、API 地址和至少一个模型名称。部分服务支持「获取」模型列表，也可手动填写。
3. 使用「测试连接」确认配置，然后打开供应商右上角的开关。
4. 在其他应用中选中文本并点击悬浮按钮，或左键点击托盘图标手动输入文本。

可以同时启用多个供应商。模型列表需要至少保留一个已配置模型；如需停止调用某个供应商，请关闭其开关。

截图翻译可在「默认 OCR」选择优先使用微信 OCR 或 RapidOCR，另一引擎自动作为兜底；旧配置默认使用微信 OCR。微信 OCR 支持本机微信 4.x。程序自动检测微信安装目录及当前用户的 `wxocr.dll` 插件；未检测到时，可在「设置 → 偏好设置 → 截图翻译 → 微信 OCR → 配置」填写 `Weixin.exe` 或安装目录。留空并保存恢复自动检测。如果尚无 OCR 插件，请先在微信中使用一次图片文字提取。本机已验证微信 4.1.7.33 / OCR 插件 8082，其他版本需要实际验证；微信升级可能改变内部接口或路径。本项目只调用用户已安装的组件，不包含腾讯引擎、模型或运行库，调用协议参考 [swigger/wechat-ocr](https://github.com/swigger/wechat-ocr)。

截图文字识别仅使用微信 OCR 和 RapidOCR。默认引擎未配置或识别失败时，自动尝试另一已配置引擎；两者均不可用时，不会发起翻译，并提示在设置中配置微信或下载 / 导入 RapidOCR。微信识别通过独立辅助进程运行，30 秒超时，结束时清理该进程及其子进程；识别过程中在系统临时目录写入一张 BMP，结束时尝试删除，不改写剪贴板。异常断电或应用被强制终止可能留下临时图片。设置页会显示最近一次微信识别失败的原因。小字号截图会进行两倍放大预处理，但很小的文字仍可能识别错误。

如需独立于微信的备用引擎，可展开「截图翻译」中的 RapidOCR 配置并点击下载地址，由默认浏览器打开 [RapidOCR-json 官方发布页](https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0)，自行下载 `RapidOCR-json_v0.2.0.7z`（约 70 MB），然后点击「导入」。软件不再提供内置下载，导入时校验官方 SHA256，仅安装中英识别需要的 PP-OCRv3 模型与引擎，不增加主程序发布包体积。RapidOCR 进程仅在识别期间运行，45 秒超时退出。

两种引擎都可能在复杂表格、手写字和艺术字体上出错。RapidOCR 路径的截图仅保留在内存中，微信 OCR 路径使用上述临时图片。识别出的文字按现有翻译设置发送给启用的供应商。取消截图会恢复原先打开的窗口，空选区和没有文字的截图不会调用翻译 API。

## 本地开发

### 环境

- Windows 11。目前实现依赖 Windows API，尚未支持 macOS / Linux。
- Node.js 22.12 或更高版本及 npm。
- Rust stable 和对应的本机构建工具链；使用 MSVC 时需要 Visual Studio Build Tools 的 C++ 桌面开发工具及 Windows SDK。
- Microsoft Edge WebView2 Runtime。
- Git。

### 从源码运行

```powershell
git clone https://github.com/wly-wf/ai_translate.git
cd ai_translate
npm ci
npm run tauri -- dev
```

开发服务器使用 `1420` 端口，启动前请确认端口未被占用。PowerShell 如限制执行 npm 脚本，可将命令中的 `npm` 替换为 `npm.cmd`。

`npm run dev` 仅启动浏览器界面预览。划词、凭据保存和翻译等桌面功能需要通过 `npm run tauri dev` 运行。

### 构建安装包

```powershell
npm run tauri -- build
```

NSIS 安装包输出在 `src-tauri/target/release/bundle/nsis/`（例如 `AI Translate_0.1.0_x64-setup.exe`），安装/卸载钩子位于 `src-tauri/windows/hooks.nsh`。目标系统缺失 WebView2 时会由安装器自动引导下载安装 Microsoft Edge WebView2 Runtime。

默认构建未进行 Windows 代码签名，下载后可能出现发布者或 SmartScreen 提示。如需签名，请参考 [Tauri 的 Windows 签名说明](https://v2.tauri.app/distribute/sign/windows/)，并在签名后计算最终安装包的哈希。程序内「关于」页面包含开源许可和第三方图标声明。

### 检查与测试

```powershell
npm test -- --run
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

真实 API 回归测试默认标记为忽略，不随普通测试执行；显式运行它们会使用本机已保存的凭据并产生 API 调用及可能的费用。发布前还应在干净的 Windows 11 环境中手动验证首次运行、退出、托盘、划词、设置保存及至少一个实际服务商的翻译。

## 项目结构

```text
src/
  main.tsx                前端入口（按窗口 label 分发）
  WindowApp.tsx           标准窗口路由容器
  windows/                主窗口、设置、添加供应商与划词悬浮按钮
  components/             共享 UI 与设置子模块（字体、OCR、快捷键）
  hooks/                  用户偏好、窗口拖拽与长按排序 Hooks
  lib/                    供应商配置、字体解析与快照工具
  styles/                 浅色/深色主题与悬浮窗样式
  assets/                 供应商图标与第三方声明
  __tests__/              前端单元测试与测试辅助
src-tauri/
  src/
    main.rs               进程入口（GUI 与辅助子进程分发）
    lib.rs                窗口、托盘、凭据与 Tauri 命令编排
    custom_providers.rs   自定义供应商持久化
    desktop/              原生边框、布局、快捷键、系统字体、自启与单实例
    ocr/                  截图选区、微信 OCR 与 RapidOCR 集成
    selection/            全局鼠标钩子、划词捕获与选区状态机
    translation/          翻译协议、方向检测、质量兜底、并发控制与网络
  windows/hooks.nsh       NSIS 安装/卸载钩子（关闭托盘进程、凭据清理）
  tauri.conf.json         桌面应用与 NSIS 安装包配置
```

`docs/` 用于本地工作文档，已加入 `.gitignore`，不纳入后续提交。

## 数据与行为说明

- 发起翻译时，待翻译文本会发送到你配置并启用的服务商；服务商可能收费并按自己的政策处理数据。不要翻译不希望发送给该服务商的敏感文本。
- API Key、代理凭据及设置保存在 Windows Credential Manager 中；WebView 的本地存储仅缓存外观设置。卸载时勾选“删除应用数据”会同时清除这些凭据与本地缓存，不勾选或覆盖升级时会保留。
- 取词优先使用 Windows UI Automation；目标控件不提供可用选区时，在符合条件的场景下临时使用 `Ctrl+C` 读取文本，并尝试安全恢复原剪贴板。
- 新翻译批次会取消旧批次的本地任务；服务端已经收到的请求不保证被取消。
- 对 DeepSeek、Xiaomi MiMo 和阿里云百炼的翻译请求会发送关闭思考的参数，其他服务使用供应商默认行为。
- 英文译文发现未允许的中文残留时，最多额外调用一次模型进行纠正。这项检查不保证翻译语义完全准确。

## 当前限制与常见问题

**选中文本后没有出现按钮？**

先确认托盘菜单中的划词翻译已开启。取词效果取决于目标应用的文本可访问性；图片、画布、部分编辑器、终端和高权限窗口可能无法获取选区，可使用截图翻译或快速翻译手动输入。

**接口能访问，但测试连接或获取模型失败？**

检查密钥、模型权限、地址和代理配置。API 请求不跟随重定向，请填写最终接口地址；部分兼容服务不支持列出模型，可手动填写模型名称。

**代理已打开，但应用仍无法连接？**

在「网络代理」中检查所选模式。「系统」模式读取 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 等环境代理配置；也可以选择自定义代理并测试连接。

**启动后找不到窗口？**

应用使用系统托盘入口；检查任务栏的隐藏图标区域。应用按单实例运行，重复启动不会创建第二个独立实例。

**首次打开设置比启动慢？**

设置窗口在首次打开时创建，后续打开会复用，以减少程序空闲时的资源占用。

## 反馈与贡献

欢迎通过 [Issues](https://github.com/wly-wf/ai_translate/issues) 提交问题或建议，也欢迎提交 Pull Request。提交前请先查看是否已有相同问题，并描述复现步骤与预期行为。

报告问题时请提供 Windows 版本、应用版本、复现步骤、预期与实际表现，以及必要的截图。提交截图或日志前请移除 API Key、代理密码和私人文本。修改代码后请运行相关检查；涉及划词或窗口交互的修改，还需要在 Windows 桌面进行手动验证。

## 发布维护者检查

1. 同步 `package.json`、`src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json` 中的版本号。
2. 运行上面的自动化检查，并在干净的 Windows 11 环境中验证可执行文件及主要功能。
3. 构建 NSIS 安装包，在干净的 Windows 11 环境中验证首次安装、覆盖升级、卸载（含清理自启与可选清理数据/凭据）及主要功能；如使用代码签名，对主程序与安装包签名后计算最终安装包的 SHA-256 哈希。
4. 在 [Releases](https://github.com/wly-wf/ai_translate/releases) 发布安装包、版本说明和已知限制。此仓库目前没有配置自动更新，后续版本可通过运行新版安装程序覆盖升级。

## 许可证

本项目源代码采用 [MIT 许可证](LICENSE)。供应商名称和标识属于各自权利人；项目内供应商图标的来源见 [图标声明](src/assets/providers/NOTICE.md)，不因本项目采用 MIT 许可证而改变其原有权利归属。
