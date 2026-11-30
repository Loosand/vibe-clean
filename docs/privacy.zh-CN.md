# 隐私与安全说明

[English](./privacy.md)

**vibeclean 坚持本地优先（Local-First）。** 所有目录扫描、L1 上下文 Token 预算统计、漂移诊断、Skill 收敛与空间清理均在你的本地机器完成。vibeclean 不包含任何埋点、遥测或统计上报，也不会上传你的 Prompt、Skill 内容或 MCP 密钥配置。

## 文件与配置的保护机制

- **默认移入系统废纸篓**：清理 AI 缓存、开发构建缓存或弃用的 AI 客户端时，默认移动至系统废纸篓（`~/.Trash` 或 Finder 废纸篓），绝不静默执行不可逆的 `rm -rf`，任何清理均可随时还原。
- **MCP 配置自动备份**：在从 JSON 或 TOML 配置文件中移除 MCP Server 条目之前，桌面端会自动在原文件同级目录生成备份（`<原文件名>.vibeclean.bak`）。
- **克制的 Skill 收敛**：全局重复副本可一键收敛到 `~/.agents/skills/` 并保留软链；项目级、Git 仓库内的物理文件默认保持独立不被强制改造，仅在用户主动操作时创建仓库内相对软链。

## 何时会发起网络请求

vibeclean 在启动和全盘扫描阶段**不发起任何后台网络请求**。仅当你在桌面端主动点击以下按钮时才会联网：

- **智能溯源**：点击查询上游来源时，仅将当前 Skill 名称发送至 `skills.sh` 公共检索接口（`https://skills.sh/api/search?q=<skill-name>`）。
- **检查 / 拉取上游更新**：点击检查更新或查看上游 Diff 时，向你已绑定仓库的 GitHub 接口（`https://api.github.com`）请求对应路径的最新提交与内容。
- **零联网 CLI**：`vibeclean` Node.js 命令行版零运行时依赖，全程不发起任何网络请求。

## 问题反馈

欢迎通过 [GitHub Issues](https://github.com/Loosand/vibeclean/issues) 提交 Bug 反馈与功能建议。提交时请尽量附带：

- 使用的 `vibeclean` 版本（如 `v1.3.0`）及形态（macOS 桌面端或 Node.js CLI）
- 系统版本与芯片架构（Apple Silicon / Intel）
- 最小化的复现步骤

上传截图或终端日志前，请注意脱敏个人用户名、本地项目路径以及 MCP 环境变量中的敏感 Token。
