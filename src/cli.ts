#!/usr/bin/env node
import path from "node:path";
import { c } from "./ansi.js";
import { detectImageProtocol } from "./icons/terminal-image.js";
import { hydrateReportSizes, runFastScan } from "./scanner/scanner.js";
import {
  printSimpleOverview,
  runCleanView,
  runMainMenu,
  runManageView,
  runUninstallView,
} from "./tui/menu.js";

type Subcommand =
  | "menu"
  | "clean"
  | "dev"
  | "manage"
  | "skills"
  | "mcp"
  | "projects"
  | "uninstall";

interface CliArgs {
  command: Subcommand;
  help: boolean;
  version: boolean;
  json: boolean;
  dryRun: boolean;
  permanent: boolean;
  icons?: string;
  projectDirs: string[];
}

const VALID = new Set<Subcommand>([
  "clean",
  "dev",
  "manage",
  "skills",
  "mcp",
  "projects",
  "uninstall",
]);

function parseArgs(argv: string[]): CliArgs {
  const args: CliArgs = {
    command: "menu",
    help: false,
    version: false,
    json: false,
    dryRun: false,
    permanent: false,
    projectDirs: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "-h" || a === "--help") args.help = true;
    else if (a === "-v" || a === "--version") args.version = true;
    else if (a === "--json") args.json = true;
    else if (a === "--dry-run") args.dryRun = true;
    else if (a === "--permanent" || a === "--no-trash") args.permanent = true;
    else if (a === "--icons") args.icons = argv[++i];
    else if (a.startsWith("--icons=")) args.icons = a.slice("--icons=".length);
    else if (a === "-p" || a === "--projects") {
      const val = argv[++i];
      if (val) args.projectDirs.push(path.resolve(val));
    } else if (VALID.has(a as Subcommand)) {
      args.command = a as Subcommand;
    } else if (!a.startsWith("-")) {
      args.projectDirs.push(path.resolve(a));
    }
  }
  return args;
}

function printHelp() {
  console.log(`
${c.bold(c.cyan("vibeclean"))} v1.3.0 — 秒开、克制的 AI 编程 & 开发缓存清理与 Skills/MCP 管家

${c.bold("用法:")}
  vibeclean [目录]         打开极简中文主菜单（~200ms 秒开，后台渐进算体积）
  vibeclean clean          清理 AI 缓存与开发缓存
  vibeclean dev            直接进入开发缓存标签页
  vibeclean manage         两级目录管理全局与项目级 Skills & MCP
  vibeclean projects       直接查看项目级 Skills & MCP
  vibeclean uninstall      清理不用的 AI 客户端（自动标出已卸载残留）

${c.bold("选项:")}
  -p, --projects <目录>    指定要扫描的项目根目录（如 /Volumes/ssd）
  --icons <mode>           强制图标模式: kitty | iterm | pixel（默认自动探测）
  --dry-run                仅预览总览，不进入交互界面
  --json                   输出 JSON（便于接入 Skill / 脚本）
  -h, --help               显示帮助
  -v, --version            显示版本
`);
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    printHelp();
    return;
  }
  if (args.version) {
    console.log("1.3.0");
    return;
  }

  const isInteractive =
    !args.json && !args.dryRun && Boolean(process.stdin.isTTY && process.stdout.isTTY);

  const imageProtocol = isInteractive
    ? await detectImageProtocol(args.icons)
    : ("pixel" as const);

  // 阶段 1：极速元数据扫描（通常 < 200ms！）
  const report = await runFastScan({
    projectDirs: args.projectDirs.length > 0 ? args.projectDirs : undefined,
  });

  if (!isInteractive) {
    // 非交互模式（--dry-run / --json）等待完整体积计算后输出
    const t0 = Date.now();
    await hydrateReportSizes(report);
    report.durationMs += Date.now() - t0;
    if (args.json) {
      console.log(JSON.stringify(report, null, 2));
    } else {
      printSimpleOverview(report);
    }
    return;
  }

  // 交互模式：立即开屏！同时在后台并发算体积，算完一项实时通知当前界面刷新
  const listeners = new Set<() => void>();
  const subscribe = (fn: () => void) => {
    listeners.add(fn);
    return () => {
      listeners.delete(fn);
    };
  };
  void hydrateReportSizes(report, () => {
    for (const fn of listeners) fn();
  });

  const opts = { permanent: args.permanent, imageProtocol, subscribe };
  if (args.command === "clean") {
    await runCleanView(report, { ...opts, initialTab: "ai" });
  } else if (args.command === "dev") {
    await runCleanView(report, { ...opts, initialTab: "dev" });
  } else if (
    args.command === "manage" ||
    args.command === "skills" ||
    args.command === "mcp"
  ) {
    await runManageView(report, { ...opts, initialTab: "global" });
  } else if (args.command === "projects") {
    await runManageView(report, { ...opts, initialTab: "project" });
  } else if (args.command === "uninstall") {
    await runUninstallView(report, opts);
  } else {
    await runMainMenu(report, opts);
  }
}

main().catch((err) => {
  console.error(c.red(`vibeclean 运行出错: ${err?.message ?? err}`));
  process.exit(1);
});
