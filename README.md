# vibeclean

> 简单、克制的 AI 编程工具清理 & Skills / MCP 管家（带像素风 Harness 图标）

没有晦涩术语，不让你做文件取证。打开 `vibeclean`，只做 3 件事：

1. **🧹 清理 AI 垃圾缓存** — 只扫 100% 删了没事的缓存，按工具折叠成一行，回车进废纸篓。
2. **🧩 管理 Skills & MCP** — 列出电脑里装的所有 Skills 和 MCP，不想要的打勾清理，重名副本一键转软链去重（不丢技能）。
3. **🗑️ 清理不用的 AI 客户端** — 按空间列出装过的 AI 客户端，弃用的直接打勾整套送进废纸篓。

## 使用方式

```bash
npx vibeclean            # 打开极简中文交互菜单（带真彩色像素图标）
npx vibeclean --dry-run  # 仅查看总览，不做任何改动
npx vibeclean clean      # 直接进入清理垃圾缓存
npx vibeclean manage     # 直接进入管理 Skills & MCP
npx vibeclean uninstall  # 直接进入清理不用的 AI 客户端
```

## 安全承诺

- **零运行时依赖**：纯 Node.js（>= 20），秒装秒跑。
- **默认进系统废纸篓**：所有清理操作均可随时在废纸篓还原。
- **内置 20+ 像素风 Harness 图标**：使用 8×8 真彩色半块像素渲染，终端原生显示。
