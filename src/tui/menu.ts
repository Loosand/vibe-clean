import readline from "node:readline";
import { c, formatBytes, padVisual, truncateVisual } from "../ansi.js";
import { cleanCacheGroup, uninstallClientItem } from "../cleaner/cleaner.js";
import { renderInlineIcon, renderPixelLogo } from "../icons/pixel-logos.js";
import {
  clearTerminalImagesSeq,
  renderPngAtSeq,
  type ImageProtocol,
} from "../icons/terminal-image.js";
import { shortenHome } from "../scanner/fs-utils.js";
import type { ClientItem, SafeCacheGroup, ScanReport } from "../types.js";
import { runPixelList, type ListRow } from "./interactive-list.js";
import { runManageBrowser } from "./manage-browser.js";

export interface UiOptions {
  permanent?: boolean;
  imageProtocol: ImageProtocol;
  subscribe?: (fn: () => void) => () => void;
}

function fmtSizeOrPending(bytes: number, pending?: boolean): string {
  if (pending) return "统计中...";
  return formatBytes(bytes);
}

/**
 * 极简非交互预览（vibeclean --dry-run）
 */
export function printSimpleOverview(report: ScanReport): void {
  console.log();
  const logo = renderPixelLogo("vibeclean");
  const info = [
    "",
    `${c.bold(c.cyan("vibeclean"))} ${c.dim(`v1.3 · 耗时 ${report.durationMs}ms`)}`,
    `AI 缓存 ${c.green(formatBytes(report.totalSafeCacheBytes))} · 开发缓存 ${c.yellow(
      formatBytes(report.totalDevCacheBytes)
    )} · 全局 ${report.skills.length} Skills / ${report.mcps.length} MCP · 项目 ${
      report.projectSkills.length
    } Skills / ${report.projectMcps.length} MCP`,
    c.dim(
      report.scannedProjectRoots.length > 0
        ? `已自动扫描项目盘: ${report.scannedProjectRoots.join(", ")}`
        : "提示: 在项目内运行或用 vibeclean /路径 扫描项目级 Skills & MCP"
    ),
    "",
    "",
    "",
  ];
  for (let i = 0; i < 7; i++) {
    console.log(`  ${logo[i]}   ${info[i]}`);
  }

  console.log(c.bold("1. 🧹 可放心清理的缓存垃圾（按工具折叠，删了不影响代码与配置）"));
  if (report.cacheGroups.length > 0) {
    console.log(c.dim("   AI 工具缓存:"));
    for (const g of report.cacheGroups) {
      console.log(
        `   ${renderInlineIcon(g.harnessId)} ${padVisual(g.title, 32)} ${c.green(
          padVisual(formatBytes(g.totalBytes), 10, "right")
        )}   ${c.dim(g.summary)}`
      );
    }
  }
  if (report.devCacheGroups.length > 0) {
    console.log(c.dim("   开发缓存:"));
    for (const g of report.devCacheGroups) {
      console.log(
        `   ${renderInlineIcon(g.harnessId)} ${padVisual(g.title, 32)} ${c.yellow(
          padVisual(formatBytes(g.totalBytes), 10, "right")
        )}   ${c.dim(g.summary)}`
      );
    }
  }
  console.log();

  console.log(
    c.bold(
      `2. 🧩 Skills & MCP（全局 ${report.skills.length}/${report.mcps.length} · 项目 ${report.projectSkills.length}/${report.projectMcps.length}）`
    )
  );
  if (report.mcps.length > 0) {
    console.log(c.dim("   全局 MCP:"));
    for (const m of report.mcps) {
      const st = m.disabled ? c.dim("已停用") : c.green("启用中");
      console.log(
        `   ${renderInlineIcon(m.harnessId)} ${padVisual(
          m.serverName,
          24
        )} ${padVisual(m.harnessName, 16)} ${st}`
      );
    }
  }
  console.log();

  console.log(c.bold("3. 🗑️ 已安装的 AI 客户端（不用的可直接卸载）"));
  for (const cl of report.clients.slice(0, 12)) {
    const tag = cl.uninstalledReason ? c.yellow(" [App已卸载]") : "";
    console.log(
      `   ${renderInlineIcon(cl.id)} ${padVisual(cl.name, 20)} ${c.cyan(
        padVisual(formatBytes(cl.totalSizeBytes), 10, "right")
      )}   ${c.dim(cl.description)}${tag}`
    );
  }
  console.log();
}

export async function runCleanView(
  report: ScanReport,
  options: UiOptions & { initialTab?: "ai" | "dev" }
): Promise<void> {
  const buildRows = (): ListRow<SafeCacheGroup>[] => {
    const aiRows: ListRow<SafeCacheGroup>[] = report.cacheGroups.map((g) => ({
      id: g.id,
      tab: "ai",
      harnessId: g.harnessId,
      title: g.title,
      subText: `${g.targets.length} 处缓存`,
      rightText: fmtSizeOrPending(g.totalBytes, g.sizePending),
      rightColor: g.sizePending
        ? "dim"
        : g.totalBytes >= 500 * 1024 * 1024
          ? "yellow"
          : "green",
      cardTitle: `${g.title} · ${fmtSizeOrPending(g.totalBytes, g.sizePending)}`,
      cardLine1: g.summary,
      cardLine2: `包含: ${g.targets.map((t) => shortenHome(t.path)).join(" , ")}`,
      sizeBytes: g.totalBytes,
      defaultChecked: true,
      data: g,
    }));

    const devRows: ListRow<SafeCacheGroup>[] = report.devCacheGroups.map((g) => ({
      id: g.id,
      tab: "dev",
      harnessId: g.harnessId,
      title: g.title,
      subText: `${g.targets.length} 处目录`,
      rightText: fmtSizeOrPending(g.totalBytes, g.sizePending),
      rightColor: g.sizePending
        ? "dim"
        : g.totalBytes >= 1024 * 1024 * 1024
          ? "red"
          : g.totalBytes >= 300 * 1024 * 1024
            ? "yellow"
            : "cyan",
      cardTitle: `${g.title} · ${fmtSizeOrPending(g.totalBytes, g.sizePending)}`,
      cardLine1: g.summary,
      cardLine2: `包含: ${g.targets.map((t) => shortenHome(t.path)).join(" , ")}`,
      sizeBytes: g.totalBytes,
      defaultChecked: false,
      data: g,
    }));

    return [...aiRows, ...devRows];
  };

  const tabs =
    options.initialTab === "dev"
      ? [
          { key: "dev", label: "开发缓存" },
          { key: "ai", label: "AI 缓存" },
        ]
      : [
          { key: "ai", label: "AI 缓存" },
          { key: "dev", label: "开发缓存" },
        ];

  await runPixelList({
    headerTitle: "🧹 清理缓存垃圾",
    headerSubtitle: () =>
      `AI 缓存 ${formatBytes(report.totalSafeCacheBytes)} · 开发缓存 ${formatBytes(
        report.totalDevCacheBytes
      )}${report.sizesReady ? "" : " (统计中...)"} · Tab/1-2 切换`,
    emptyText: "✓ 很干净，当前分类没有可清理的缓存",
    confirmVerb: "移入废纸篓清理",
    imageProtocol: options.imageProtocol,
    tabs,
    getRows: buildRows,
    subscribe: options.subscribe,
    onExecute: async (row) => {
      const res = await cleanCacheGroup(row.data, options);
      if (res.ok) {
        // In-place memory update so returning to main menu needs 0ms rescan!
        row.data.totalBytes = 0;
        report.totalSafeCacheBytes = report.cacheGroups.reduce(
          (s, g) => s + g.totalBytes,
          0
        );
        report.totalDevCacheBytes = report.devCacheGroups.reduce(
          (s, g) => s + g.totalBytes,
          0
        );
      }
      return res;
    },
  });
}

export async function runManageView(
  report: ScanReport,
  options: UiOptions & { initialTab?: "global" | "project" }
): Promise<void> {
  await runManageBrowser(report, {
    permanent: options.permanent,
    imageProtocol: options.imageProtocol,
    initialTab: options.initialTab ?? "global",
  });
}

export async function runUninstallView(
  report: ScanReport,
  options: UiOptions
): Promise<void> {
  const buildRows = (): ListRow<ClientItem>[] => {
    const candidates = report.clients
      .filter((cl) => cl.id !== "agents-shared" && cl.paths.length > 0)
      .sort((a, b) => {
        const ua = a.uninstalledReason ? 1 : 0;
        const ub = b.uninstalledReason ? 1 : 0;
        if (ub !== ua) return ub - ua;
        return b.totalSizeBytes - a.totalSizeBytes;
      });

    return candidates.map((cl) => ({
      id: `cl-${cl.id}`,
      harnessId: cl.id,
      title: cl.uninstalledReason
        ? `${cl.name}  [App已卸载]`
        : cl.autoDiscovered
          ? `${cl.name}  [自动发现]`
          : cl.name,
      subText: cl.description,
      rightText: fmtSizeOrPending(cl.totalSizeBytes, cl.sizePending),
      rightColor: cl.sizePending
        ? "dim"
        : cl.uninstalledReason
          ? "yellow"
          : cl.totalSizeBytes >= 500 * 1024 * 1024
            ? "red"
            : cl.totalSizeBytes >= 100 * 1024 * 1024
              ? "yellow"
              : "cyan",
      cardTitle: `${cl.name} · 共占用 ${fmtSizeOrPending(
        cl.totalSizeBytes,
        cl.sizePending
      )}`,
      cardLine1: cl.uninstalledReason
        ? `⚠ ${cl.uninstalledReason} · ${cl.description}`
        : `${cl.description} · 勾选后将清理该工具的全部本地配置与数据`,
      cardLine2: `目录: ${cl.paths.map((p) => shortenHome(p.path)).join(" , ")}`,
      sizeBytes: cl.totalSizeBytes,
      data: cl,
    }));
  };

  await runPixelList({
    headerTitle: "🗑️ 卸载不用的 AI 客户端",
    headerSubtitle: () =>
      `共 ${report.clients.length} 个客户端${
        report.sizesReady ? "" : " (体积后台统计中...)"
      } · 整套配置一键移入废纸篓`,
    emptyText: "未检测到可卸载的 AI 客户端",
    confirmVerb: "整套移入废纸篓",
    imageProtocol: options.imageProtocol,
    getRows: buildRows,
    subscribe: options.subscribe,
    onExecute: async (row) => {
      const res = await uninstallClientItem(row.data, options);
      if (res.ok) {
        row.data.totalSizeBytes = 0;
        report.totalClientsBytes = report.clients.reduce(
          (s, cl) => s + cl.totalSizeBytes,
          0
        );
      }
      return res;
    },
  });
}

type MainChoice = "clean" | "manage" | "uninstall" | "quit";

export async function runMainMenu(
  report: ScanReport,
  options: UiOptions
): Promise<void> {
  let cursor = 0;

  const getItems = () => [
    {
      key: "clean" as MainChoice,
      icon: "🧹",
      title: "清理缓存垃圾（AI 缓存 + 开发缓存）",
      hint: `AI 缓存 ${formatBytes(report.totalSafeCacheBytes)} · 开发缓存 ${formatBytes(
        report.totalDevCacheBytes
      )}${report.sizesReady ? "（均可安全重建，删了不影响源码与配置）" : " · 后台统计中..."}`,
    },
    {
      key: "manage" as MainChoice,
      icon: "🧩",
      title: "管理 Skills & MCP（全局 + 项目）",
      hint: `全局 ${report.skills.length} Skills / ${report.mcps.length} MCP  ·  项目 ${report.projectSkills.length} Skills / ${report.projectMcps.length} MCP`,
    },
    {
      key: "uninstall" as MainChoice,
      icon: "🗑️ ",
      title: "清理不用的 AI 客户端",
      hint: `已发现 ${report.clients.length} 个 AI 工具（总占用 ${formatBytes(
        report.totalClientsBytes
      )}${report.sizesReady ? "" : "..."}），含自动嗅探与已卸载残留`,
    },
  ];

  const pick = (): Promise<MainChoice> =>
    new Promise((resolve) => {
      let pngDrawn = false;

      const render = (forceImage = false) => {
        const items = getItems();
        const cols = Math.max(76, process.stdout.columns || 98);
        const width = Math.min(cols - 4, 84);
        const textMax = Math.max(30, cols - 20);
        const lines: string[] = [""];

        let clearImg = "";
        let pngSeq = "";
        if (options.imageProtocol === "kitty") {
          if (forceImage || !pngDrawn) {
            clearImg = clearTerminalImagesSeq("kitty");
            pngSeq = renderPngAtSeq("kitty", "vibeclean", 2, 3, 5) ?? "";
            pngDrawn = true;
          }
        } else if (options.imageProtocol === "iterm") {
          pngSeq = renderPngAtSeq("iterm", "vibeclean", 2, 3, 5) ?? "";
        }

        const fallbackLogo =
          options.imageProtocol === "pixel" ? renderPixelLogo("vibeclean") : null;
        const topClientsStrip = report.clients
          .slice(0, 7)
          .map((cl) => `${renderInlineIcon(cl.id)} ${cl.name}`)
          .join("  ");
        const protoTag =
          options.imageProtocol === "kitty"
            ? "HD PNG"
            : options.imageProtocol === "iterm"
              ? "PNG"
              : "Pixel";

        const brandLines = [
          "",
          `${c.bold(c.cyan("vibeclean"))} ${c.dim(
            `v1.3 · ${protoTag}${report.sizesReady ? "" : " · 后台统计体积中..."}`
          )}`,
          truncateVisual("简单、克制的 AI 工具清理 & Skills / MCP 管家", textMax),
          c.dim(truncateVisual(`已发现: ${topClientsStrip}`, textMax)),
          c.dim(
            truncateVisual(
              report.scannedProjectRoots.length > 0
                ? `项目盘: ${report.scannedProjectRoots.join(", ")}`
                : "项目盘: 当前目录（可传 vibeclean /路径 指定）",
              textMax
            )
          ),
          "",
          "",
        ];
        const blankSlot = "              ";
        for (let r = 0; r < 7; r++) {
          const left = fallbackLogo ? (fallbackLogo[r] ?? blankSlot) : blankSlot;
          lines.push(`  ${left}   ${brandLines[r]}`);
        }

        lines.push(`  ${c.gray("─".repeat(width))}`);
        lines.push("");

        for (let i = 0; i < items.length; i++) {
          const it = items[i];
          const isCur = i === cursor;
          const ptr = isCur ? c.cyan(c.bold("❯")) : " ";
          const title = isCur ? c.bold(c.cyan(it.title)) : c.bold(it.title);
          lines.push(`  ${ptr} ${it.icon}  ${title}`);
          lines.push(`        ${c.dim(truncateVisual(it.hint, width - 6))}`);
          lines.push("");
        }

        lines.push(`  ${c.gray("─".repeat(width))}`);
        lines.push(
          c.dim("  ↑↓ 选择 · Enter 进入 · 所有清理默认移入废纸篓可撤销 · q 退出")
        );

        process.stdout.write(clearImg + "\x1b[H\x1b[2J" + lines.join("\n") + pngSeq);
      };

      const stdin = process.stdin;
      const wasRaw = stdin.isRaw;
      const onResize = () => render(true);
      const unsubscribe = options.subscribe
        ? options.subscribe(() => render(false))
        : undefined;

      const finish = (choice: MainChoice) => {
        unsubscribe?.();
        stdin.removeListener("keypress", onKey);
        process.stdout.removeListener("resize", onResize);
        if (stdin.isTTY) stdin.setRawMode(Boolean(wasRaw));
        stdin.pause();
        process.stdout.write(
          clearTerminalImagesSeq(options.imageProtocol) + "\x1b[?25h\x1b[?1049l"
        );
        resolve(choice);
      };

      const onKey = (_str: string, key: readline.Key) => {
        if (!key) return;
        const items = getItems();
        if (
          (key.ctrl && key.name === "c") ||
          key.name === "q" ||
          key.name === "escape"
        ) {
          finish("quit");
          return;
        }
        if (key.name === "up" || key.name === "k") {
          cursor = (cursor - 1 + items.length) % items.length;
          render(false);
          return;
        }
        if (key.name === "down" || key.name === "j") {
          cursor = (cursor + 1) % items.length;
          render(false);
          return;
        }
        if (key.name === "return") {
          finish(items[cursor].key);
        }
      };

      process.stdout.write("\x1b[?1049h\x1b[?25l");
      readline.emitKeypressEvents(stdin);
      if (stdin.isTTY) stdin.setRawMode(true);
      stdin.resume();
      stdin.on("keypress", onKey);
      process.stdout.on("resize", onResize);
      render(true);
    });

  while (true) {
    const choice = await pick();
    if (choice === "quit") return;
    if (choice === "clean") await runCleanView(report, options);
    else if (choice === "manage") await runManageView(report, options);
    else if (choice === "uninstall") await runUninstallView(report, options);
    // 零重扫秒回主菜单！
  }
}
