<p align="center">
  <img src="./assets/icon.svg" alt="vibeclean" width="112" />
</p>

<h1 align="center">vibeclean</h1>

<p align="center">
  <b>AI 编程时代的原生控制面板：统一管理 Skills、MCP 与安全空间维护。</b><br />
  基于 Rust 原生桌面引擎打造，附带零依赖 Node.js CLI。本地优先、默认进废纸篓、一切可撤销。
</p>

<p align="center">
  <a href="./README.md">English</a> · 简体中文
</p>

<p align="center">
  <a href="https://github.com/Loosand/vibeclean/releases/latest"><img src="./.github/assets/download-zh.svg" alt="下载 vibeclean" width="208" /></a>
</p>

<p align="center">
  <a href="./LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-2f6feb" /></a>
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-b7410e" />
  <img alt="Platform: macOS" src="https://img.shields.io/badge/macOS-13%2B-555" />
  <img alt="CLI: npx vibeclean" src="https://img.shields.io/badge/CLI-npx%20vibeclean-0ea5e9" />
</p>

<p align="center">
  <a href="#为什么做-vibeclean">为什么做 vibeclean</a> ·
  <a href="#核心功能">核心功能</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#隐私与安全">隐私与安全</a> ·
  <a href="#开源协议">开源协议</a>
</p>

<p align="center">
  <img src="./.github/assets/readme-overview.webp" width="100%" alt="vibeclean 桌面端总览视图：展示全局客户端（通用 Agents、Claude Code、Cursor、Antigravity、Codex、OpenCode）、L1 上下文预算与项目目录。" />
</p>

---

## 为什么做 vibeclean

**AI 编程工具越多，本地配置越碎片化。** Claude Code、Codex、Cursor、Windsurf、Zed、Antigravity、Kiro……每个工具各自维护一份配置目录、缓存、MCP 列表，以及同一份 `SKILL.md` 的重复副本。vibeclean 帮你用一套克制的界面统一掌控 20+ AI 工具。

**用一个真相源管好所有 Skills 与 MCP。** 全局与项目级 Skill 一览无余，实时计算 L1 上下文 Token 预算；一旦不同工具里的副本发生分叉或重复，直接对比差异并一键收敛到 `~/.agents/skills/` 软链，同时绝不强行改动 Git 仓库内的项目文件。

**清理数十 GB 空间，不让你做文件取证。** 只扫描 100% 可安全重建的 AI 缓存、常见开发构建缓存（`pnpm`、`Bun`、`npm`、`Homebrew`、`uv/pip`、`Go`、`Rust/Cargo`、`Playwright`、`Xcode` 等）以及弃用的 AI 客户端。所有清理操作默认移入系统废纸篓，随时可还原。

**Rust 原生桌面端（约 3.8 MB）+ 零依赖 CLI。** 桌面端基于 Rust 自研 CPU 光栅化引擎与 macOS `IOSurface` 渲染，秒开且无 Electron 内存开销；偏爱终端也可以直接 `npx vibeclean` 即开即用。

---

## 核心功能

### Skills 管家与 L1 上下文预算

<p align="center">
  <img src="./.github/assets/readme-home.webp" width="100%" alt="vibeclean 桌面端 Skills Studio 主界面：展示跨工具统一 Skill 列表、L1 Token 预算与 Markdown 精排阅读视图。" />
</p>

<p align="center">
  <img src="./.github/assets/readme-skills.webp" width="100%" alt="vibeclean Skills 分布与跨工具同步视图：识别全局重复副本并一键收敛到 ~/.agents/skills。" />
</p>

在一个统一视图中管理所有全局与项目级 `SKILL.md`：

- **跨工具分布矩阵**：一眼看清每个 Skill 在 `~/.agents`、Claude Code、Codex、Cursor、Windsurf、Zed 等工具中是物理副本还是软链引用。
- **L1 Token 预算观测**：统计已安装 Skill 的元信息 Prompt 占用，避免上下文窗口被悄然撑爆。
- **精排 Markdown 阅读、内联编辑与版本追溯**：支持富文本排版预览、快速编辑、本地快照、Git 提交历史、`skills.sh` 智能溯源以及 GitHub 上游 Diff 对比更新。

### MCP 服务控制面板

<p align="center">
  <img src="./.github/assets/readme-mcp-dark.webp" width="100%" alt="vibeclean 深色模式 MCP 控制面板：统一列出 Claude Code、Codex、Cursor、Windsurf 与项目级配置中的 MCP 服务并支持一键同步。" />
</p>

告别手动在 `claude.json`、`config.toml` 和各个 IDE 配置之间反复翻找：

- **全量 MCP 总览**：聚合全局与项目级的 `stdio` / HTTP / SSE 服务条目，展示实际执行命令与地址。
- **跨端漂移检测与一键同步**：自动识别不同客户端间的配置不一致，支持将已有 MCP 一键同步到其他客户端。
- **带自动备份的安全移除**：修改 JSON 或 TOML 移除服务前，自动在同级目录保留 `.vibeclean.bak` 备份。

### 漂移诊断与一键收敛

<p align="center">
  <img src="./.github/assets/readme-diagnostics.webp" width="100%" alt="vibeclean 漂移诊断与标准指南视图：展示全局内容分叉与重复副本检测、L1 上下文总预算以及分层治理说明。" />
</p>

在配置失控前主动发现问题：

- **全局副本漂移诊断**：准确区分「内容完全一致的重复副本（Duplicate）」与「已各自修改的分叉副本（Diverged）」，支持先看差异再安全收敛到 `~/.agents/skills/`。
- **尊重项目独立性**：项目级 Skill 与 Git 仓库内软链保持清晰隔离，不会误伤仓库结构。

### 空间维护（AI 缓存 / 开发缓存 / 客户端卸载）

<p align="center">
  <img src="./.github/assets/readme-space.webp" width="100%" alt="vibeclean 空间维护视图：展示 Xcode、pnpm、Bun、npm、Homebrew、Playwright、Go、Python 与 Rust 缓存及一键移入废纸篓。" />
</p>

没有晦涩术语，按工具折叠成一行，按需清理：

- **AI 缓存**：只扫可安全重建的日志、模型/索引缓存与临时目录。
- **开发缓存**：覆盖 `Xcode DerivedData/模拟器`、`pnpm store`、`Bun`、`npm/_npx`、`Yarn`、`Homebrew`、`Python (uv/pip)`、`Go`、`Rust/Cargo`、`Playwright/Puppeteer`、`CocoaPods/SwiftPM`、`Gradle`（默认不勾选，按需清理）。
- **卸载弃用客户端**：按占用空间列出装过的 AI 客户端及其残留目录，一键整套送入废纸篓。

### 零依赖终端交互 CLI

纯 Node.js（>= 20）实现，零运行时依赖，支持 Ghostty / Kitty / WezTerm / iTerm2 原生高清图标与 8×8 真彩色像素图标：

```bash
npx vibeclean            # 打开极简交互菜单
npx vibeclean --dry-run  # 仅查看扫描总览，不做任何改动
npx vibeclean clean      # 直接清理 AI 垃圾缓存
npx vibeclean dev        # 直接清理开发与包管理器缓存
npx vibeclean manage     # 直接进入 Skills & MCP 管理
npx vibeclean uninstall  # 直接清理不用的 AI 客户端
```

---

## 快速开始

### macOS 桌面端（macOS 13+）

前往 [GitHub Releases](https://github.com/Loosand/vibeclean/releases/latest) 下载最新版 DMG 安装包，打开后将 **vibeclean** 拖入 **Applications（应用程序）** 即可。

> [!NOTE]
> 若当前 Release 尚未接入 Apple 公证导致首次打开触发 Gatekeeper 拦截，可右键 `vibeclean.app` → **打开**，或在终端执行 `xattr -dr com.apple.quarantine /Applications/vibeclean.app`。

### 命令行 CLI（Node.js >= 20）

```bash
npx vibeclean --dry-run
```

<details>
<summary>开发者说明：仓库结构、测试与打包</summary>

#### 仓库结构

| 路径 | 说明 |
| --- | --- |
| `src/` | 零依赖 Node.js CLI 与交互式终端界面 |
| `desktop/src/` | Rust 原生 macOS 桌面端（`scanner`、`cleaner`、`skills_ops`、`provenance`、`editor`、`rich_markdown`、`ui`） |
| `assets/icons/` | 128×128 RGBA 圆角矩形品牌图标（AI 工具与开发工具链） |
| `skills/vibeclean/` | 配套 Skill 定义 |

#### CLI 开发与校验

```bash
pnpm install --frozen-lockfile
pnpm run typecheck
pnpm run build
node dist/cli.js --dry-run
```

#### 桌面端测试与打包

> **关于 `winc` 依赖**：桌面端依赖同级目录的 `../../winc/crates/winc-{render,preview,typeset,syntax}` 原生渲染与排版引擎，从源码编译桌面端前需确保 `../winc` 已检出。

```bash
cd desktop
cargo test
./bundle-macos.sh         # 编译 Release 并打包 desktop/vibeclean.app
./bundle-macos.sh --dmg   # 同时生成 desktop/vibeclean-<version>-macos.dmg
```

</details>

---

## 隐私与安全

vibeclean 全程在本地运行，没有任何遥测上报。所有清理默认移入系统废纸篓，修改 MCP 配置自动保留 `.vibeclean.bak` 备份；仅在你主动点击「智能溯源」或「检查上游更新」时才请求 `skills.sh` 或 GitHub API。

完整说明请参阅 [隐私与安全说明](./docs/privacy.zh-CN.md)。

---

## 开源协议

基于 [MIT License](./LICENSE) 开源。
