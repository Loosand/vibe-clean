import readline from "node:readline";
import { c, formatBytes, padVisual, truncateVisual } from "../ansi.js";
import { cleanSkillItem, removeMcpItem } from "../cleaner/cleaner.js";
import { renderInlineIcon, renderPixelLogo } from "../icons/pixel-logos.js";
import {
  clearTerminalImagesSeq,
  renderPngAtSeq,
  type ImageProtocol,
} from "../icons/terminal-image.js";
import { shortenHome } from "../scanner/fs-utils.js";
import type { ActionResult, McpItem, ScanReport, SkillItem } from "../types.js";

type FolderTab = "global" | "project";

interface FolderGroup {
  id: string;
  tab: FolderTab;
  harnessId: string;
  name: string;
  skills: SkillItem[];
  mcps: McpItem[];
  totalBytes: number;
  symlinkNote?: string;
  duplicateCount: number;
  rootHint: string;
}

type ChildEntry =
  | { kind: "mcp"; id: string; item: McpItem }
  | { kind: "skill"; id: string; item: SkillItem };

function buildFolders(report: ScanReport): FolderGroup[] {
  const folders: FolderGroup[] = [];

  // 1. Global client folders (grouped by harnessId)
  const globalMap = new Map<string, FolderGroup>();
  const ensureGlobal = (harnessId: string, label: string) => {
    let g = globalMap.get(harnessId);
    if (!g) {
      const clientInfo = report.clients.find((cl) => cl.id === harnessId);
      g = {
        id: `g-${harnessId}`,
        tab: "global",
        harnessId,
        name: clientInfo?.name ?? label,
        skills: [],
        mcps: [],
        totalBytes: 0,
        duplicateCount: 0,
        rootHint: clientInfo?.paths[0] ? shortenHome(clientInfo.paths[0].path) : "",
      };
      globalMap.set(harnessId, g);
    }
    return g;
  };

  for (const m of report.mcps) {
    const g = ensureGlobal(m.harnessId, m.harnessName);
    g.mcps.push(m);
  }
  for (const s of report.skills) {
    const g = ensureGlobal(s.harnessId, s.sourceLabel);
    g.skills.push(s);
    g.totalBytes += s.sizeBytes;
    if (s.duplicateOf) g.duplicateCount++;
  }

  for (const g of globalMap.values()) {
    const linked = g.skills.filter((s) => s.linkedBy.length > 0);
    if (linked.length > 0) {
      const targets = [
        ...new Set(linked.flatMap((s) => s.linkedBy.map((l) => l.label))),
      ];
      g.symlinkNote = `含 ${linked.length} 个软链共享给 ${targets.join("·")}`;
    }
    folders.push(g);
  }

  // 2. Project folders (grouped by projectName)
  const projMap = new Map<string, FolderGroup>();
  const ensureProj = (projName: string, samplePath: string) => {
    let g = projMap.get(projName);
    if (!g) {
      const parts = samplePath.split("/");
      const idx = parts.lastIndexOf(projName);
      const projRoot = idx > 0 ? parts.slice(0, idx + 1).join("/") : samplePath;
      g = {
        id: `p-${projName}`,
        tab: "project",
        harnessId: "project",
        name: projName,
        skills: [],
        mcps: [],
        totalBytes: 0,
        duplicateCount: 0,
        rootHint: shortenHome(projRoot),
      };
      projMap.set(projName, g);
    }
    return g;
  };

  for (const m of report.projectMcps) {
    const pName = m.projectName ?? m.harnessName;
    const g = ensureProj(pName, m.configFile);
    g.mcps.push(m);
  }
  for (const s of report.projectSkills) {
    const pName = s.projectName ?? "unknown";
    const g = ensureProj(pName, s.realDir);
    g.skills.push(s);
    g.totalBytes += s.sizeBytes;
  }

  for (const g of projMap.values()) {
    const linked = g.skills.filter((s) => s.linkedBy.length > 0);
    if (linked.length > 0) {
      const src = linked[0].sourceLabel;
      const targets = [
        ...new Set(linked.flatMap((s) => s.linkedBy.map((l) => l.label))),
      ];
      g.symlinkNote = `${targets.join("/")} ⇄ ${src} 软链共享`;
    }
    folders.push(g);
  }

  // Sort folders by total item count descending, then name
  folders.sort((a, b) => {
    const ca = a.skills.length + a.mcps.length;
    const cb = b.skills.length + b.mcps.length;
    if (cb !== ca) return cb - ca;
    return a.name.localeCompare(b.name);
  });

  return folders;
}

function getFolderChildren(folder: FolderGroup): ChildEntry[] {
  const out: ChildEntry[] = [];
  for (const m of folder.mcps) out.push({ kind: "mcp", id: m.id, item: m });
  for (const s of folder.skills) out.push({ kind: "skill", id: s.id, item: s });
  return out;
}

export async function runManageBrowser(
  report: ScanReport,
  options: {
    permanent?: boolean;
    imageProtocol: ImageProtocol;
    initialTab?: FolderTab;
  }
): Promise<ActionResult[]> {
  const { imageProtocol } = options;
  const allFolders = buildFolders(report);

  let activeTab: FolderTab = options.initialTab ?? "global";
  let openFolder: FolderGroup | null = null;
  let folderCursor = 0;
  let folderScroll = 0;
  let itemCursor = 0;
  let itemScroll = 0;

  const selected = new Set<string>();
  const doneMap = new Map<string, ActionResult>();
  let confirming = false;
  let busyMsg: string | null = null;
  let banner: string | null = null;

  const getVisibleFolders = () => allFolders.filter((f) => f.tab === activeTab);

  const render = () => {
    const cols = Math.max(76, process.stdout.columns || 100);
    const termRows = Math.max(22, process.stdout.rows || 32);
    const lines: string[] = [];

    if (!openFolder) {
      // ================= LEVEL 1: FOLDER DIRECTORY VIEW =================
      const visFolders = getVisibleFolders();
      if (visFolders.length === 0) {
        folderCursor = 0;
        folderScroll = 0;
      } else {
        if (folderCursor >= visFolders.length) folderCursor = visFolders.length - 1;
        if (folderCursor < 0) folderCursor = 0;
      }

      const sub =
        activeTab === "global"
          ? "按客户端分组 · Enter/→ 进入管理其 Skills 与 MCP"
          : `按项目目录分组${
              report.scannedProjectRoots.length
                ? ` (${report.scannedProjectRoots.join(", ")})`
                : ""
            }`;
      lines.push(
        ` ${c.bold(c.cyan("🧩 管理 Skills & MCP"))}  ${c.dim(
          truncateVisual(sub, Math.max(10, cols - 26))
        )}`
      );

      const gCnt = allFolders.filter((f) => f.tab === "global").length;
      const pCnt = allFolders.filter((f) => f.tab === "project").length;
      const tab1 = ` 1:全局客户端(${gCnt}) `;
      const tab2 = ` 2:项目目录(${pCnt}) `;
      lines.push(
        ` ${activeTab === "global" ? c.inverse(c.bold(tab1)) : c.dim(tab1)}  ${
          activeTab === "project" ? c.inverse(c.bold(tab2)) : c.dim(tab2)
        }`
      );
      lines.push(c.gray("─".repeat(cols)));

      const listHeight = Math.max(5, termRows - 13);
      if (folderCursor < folderScroll) folderScroll = folderCursor;
      if (folderCursor >= folderScroll + listHeight) {
        folderScroll = folderCursor - listHeight + 1;
      }

      const rightW = 10;
      const statsW = 28;
      const prefixW = 8; // " ❯ ▸ ◈ "
      const nameW = Math.max(16, cols - prefixW - statsW - rightW - 4);

      if (visFolders.length === 0) {
        lines.push("");
        lines.push(
          `   ${c.dim("当前分类为空（可用 vibeclean /你的代码目录 扫描项目级配置）")}`
        );
        for (let i = 2; i < listHeight; i++) lines.push("");
      } else {
        const slice = visFolders.slice(folderScroll, folderScroll + listHeight);
        for (let i = 0; i < listHeight; i++) {
          const f = slice[i];
          if (!f) {
            lines.push("");
            continue;
          }
          const idx = folderScroll + i;
          const isCur = idx === folderCursor;
          const ptr = isCur ? c.cyan(c.bold("❯")) : " ";
          const icon = renderInlineIcon(f.harnessId);

          const parts: string[] = [];
          if (f.skills.length > 0) parts.push(`${f.skills.length} Skills`);
          if (f.mcps.length > 0) parts.push(`${f.mcps.length} MCP`);
          if (f.duplicateCount > 0) parts.push(`${f.duplicateCount}重名`);
          const statsRaw = padVisual(parts.join(" · "), statsW, "left");

          const nameRaw = padVisual(f.name + "/", nameW, "left");
          const nameStr = isCur ? c.bold(c.cyan(nameRaw)) : nameRaw;
          const sizeStr = padVisual(
            f.totalBytes > 0 ? formatBytes(f.totalBytes) : "配置",
            rightW,
            "right"
          );

          lines.push(
            ` ${ptr} ▸ ${icon} ${nameStr} ${c.dim(statsRaw)} ${c.cyan(sizeStr)}`
          );
        }
      }

      lines.push(c.gray("─".repeat(cols)));
      const cardStartRow = lines.length + 1;
      const cur = visFolders[folderCursor];
      const textMax = Math.max(30, cols - 20);
      let pngSeq: string | null = null;

      if (cur) {
        pngSeq = renderPngAtSeq(
          imageProtocol,
          cur.harnessId,
          cardStartRow + 1,
          3,
          5
        );
        const fallbackLogo = pngSeq ? null : renderPixelLogo(cur.harnessId);
        const summaryParts: string[] = [];
        if (cur.skills.length > 0) summaryParts.push(`${cur.skills.length} 个 Skills`);
        if (cur.mcps.length > 0) summaryParts.push(`${cur.mcps.length} 个 MCP`);

        const line1 = cur.symlinkNote
          ? `包含 ${summaryParts.join("、")}  ·  ${cur.symlinkNote}`
          : `包含 ${summaryParts.join("、")}（按 Enter 进入查看和清理）`;
        const sampleNames = [
          ...cur.mcps.slice(0, 3).map((m) => `MCP:${m.serverName}`),
          ...cur.skills.slice(0, 4).map((s) => s.name),
        ].join(", ");

        const rightLines = [
          "",
          c.bold(truncateVisual(`${cur.name}/  (${cur.rootHint})`, textMax)),
          truncateVisual(line1, textMax),
          c.dim(truncateVisual(`预览: ${sampleNames}`, textMax)),
          "",
          c.dim("按 Enter 或 → 展开此目录 · Tab / 1-2 切换全局与项目"),
          "",
        ];
        const blankSlot = "              ";
        for (let i = 0; i < 7; i++) {
          const left = fallbackLogo ? (fallbackLogo[i] ?? blankSlot) : blankSlot;
          lines.push(`  ${left}   ${rightLines[i] ?? ""}`);
        }
      } else {
        for (let i = 0; i < 7; i++) lines.push("");
      }

      lines.push(
        c.dim(
          truncateVisual(
            " ↑↓/jk 选择目录 · Enter/→ 打开目录 · Tab/1-2 切换全局/项目 · q 返回主菜单",
            cols - 1
          )
        )
      );

      process.stdout.write(
        clearTerminalImagesSeq(imageProtocol) +
          "\x1b[H\x1b[2J" +
          lines.join("\n") +
          (pngSeq ?? "")
      );
      return;
    }

    // ================= LEVEL 2: INSIDE A FOLDER =================
    const children = getFolderChildren(openFolder);
    if (children.length === 0) {
      itemCursor = 0;
      itemScroll = 0;
    } else {
      if (itemCursor >= children.length) itemCursor = children.length - 1;
      if (itemCursor < 0) itemCursor = 0;
    }

    const breadcrumb = `🧩 ${openFolder.tab === "global" ? "全局客户端" : "项目目录"} › ${openFolder.name}`;
    const subInfo = openFolder.symlinkNote
      ? `${openFolder.skills.length} Skills · ${openFolder.mcps.length} MCP · ${openFolder.symlinkNote}`
      : `${openFolder.skills.length} Skills · ${openFolder.mcps.length} MCP · ${openFolder.rootHint}`;
    lines.push(
      ` ${c.bold(c.cyan(breadcrumb))}  ${c.dim(
        truncateVisual(subInfo, Math.max(10, cols - breadcrumb.length - 6))
      )}`
    );
    lines.push(c.gray("─".repeat(cols)));

    const listHeight = Math.max(5, termRows - 12);
    if (itemCursor < itemScroll) itemScroll = itemCursor;
    if (itemCursor >= itemScroll + listHeight) {
      itemScroll = itemCursor - listHeight + 1;
    }

    const rightW = 13;
    const tagW = 24;
    const prefixW = 15; // " ❯ [x] [MCP]  "
    const nameW = Math.max(16, cols - prefixW - tagW - rightW - 4);

    const slice = children.slice(itemScroll, itemScroll + listHeight);
    for (let i = 0; i < listHeight; i++) {
      const ch = slice[i];
      if (!ch) {
        lines.push("");
        continue;
      }
      const idx = itemScroll + i;
      const isCur = idx === itemCursor;
      const res = doneMap.get(ch.id);
      const isSel = selected.has(ch.id);

      const ptr = isCur ? c.cyan(c.bold("❯")) : " ";
      const check = res
        ? res.ok
          ? c.green("[✓]")
          : c.red("[!]")
        : isSel
          ? c.cyan("[x]")
          : c.dim("[ ]");

      if (ch.kind === "mcp") {
        const m = ch.item;
        const badge = c.magenta("MCP  ");
        const titleRaw = padVisual(m.serverName, nameW, "left");
        const titleStr = isCur ? c.bold(c.cyan(titleRaw)) : res?.ok ? c.dim(titleRaw) : titleRaw;
        const midRaw = padVisual(
          m.scope === "project" ? m.harnessName.replace(`${m.projectName} `, "") : m.transport,
          tagW,
          "left"
        );
        const rightRaw = padVisual(
          m.disabled ? "已停用" : m.isMultiClient ? "多端重复" : "启用中",
          rightW,
          "right"
        );
        const rightStr = res?.ok
          ? c.dim(rightRaw)
          : m.disabled
            ? c.dim(rightRaw)
            : m.isMultiClient
              ? c.yellow(rightRaw)
              : c.green(rightRaw);
        lines.push(` ${ptr} ${check} ${badge} ${titleStr} ${c.dim(midRaw)} ${rightStr}`);
      } else {
        const s = ch.item;
        const linkLabels = [...new Set(s.linkedBy.map((l) => l.label))];
        const hasLinks = linkLabels.length > 0;
        const badge = s.duplicateOf
          ? c.yellow("重名 ")
          : hasLinks
            ? c.green("共享 ")
            : c.cyan("Skill");
        const titleRaw = padVisual(s.name, nameW, "left");
        const titleStr = isCur ? c.bold(c.cyan(titleRaw)) : res?.ok ? c.dim(titleRaw) : titleRaw;
        const midText = hasLinks
          ? `${s.sourceLabel} ⇄ ${linkLabels.join("·")}`
          : s.sourceLabel;
        const midRaw = padVisual(midText, tagW, "left");
        const rightRaw = padVisual(
          s.duplicateOf
            ? "可去重"
            : hasLinks
              ? `⇄${linkLabels.length + 1} ${formatBytes(s.sizeBytes)}`
              : formatBytes(s.sizeBytes),
          rightW,
          "right"
        );
        const rightStr = res?.ok
          ? c.dim(rightRaw)
          : s.duplicateOf
            ? c.yellow(rightRaw)
            : hasLinks
              ? c.green(rightRaw)
              : c.cyan(rightRaw);
        lines.push(` ${ptr} ${check} ${badge} ${titleStr} ${c.dim(midRaw)} ${rightStr}`);
      }
    }

    lines.push(c.gray("─".repeat(cols)));
    const cardStartRow = lines.length + 1;
    const cur = children[itemCursor];
    const activeSel = children.filter((ch) => selected.has(ch.id) && !doneMap.has(ch.id));
    const selBytes = activeSel.reduce(
      (s, ch) => s + (ch.kind === "skill" ? ch.item.sizeBytes : 0),
      0
    );

    const statusLine = busyMsg
      ? c.yellow(c.bold(`⏳ ${busyMsg}`))
      : confirming
        ? `${c.bold("确认:")} 清理/去重 ${c.bold(String(activeSel.length))} 项？按 ${c.bold(
            c.green("y")
          )} 执行，其他键取消`
        : banner
          ? banner
          : `已勾选 ${c.bold(c.cyan(String(activeSel.length)))} 项${
              selBytes > 0 ? ` · ${formatBytes(selBytes)}` : ""
            }  ${c.dim("(移入系统废纸篓，随时可还原)")}`;

    const textMax = Math.max(30, cols - 20);
    let pngSeq: string | null = null;

    if (cur) {
      const iconId =
        cur.kind === "mcp"
          ? cur.item.harnessId
          : openFolder.tab === "project"
            ? "project"
            : cur.item.harnessId;
      pngSeq = renderPngAtSeq(imageProtocol, iconId, cardStartRow + 1, 3, 5);
      const fallbackLogo = pngSeq ? null : renderPixelLogo(iconId);
      const res = doneMap.get(cur.id);

      let cardTitle = "";
      let cardLine1 = "";
      let cardLine2 = "";

      if (cur.kind === "mcp") {
        const m = cur.item;
        cardTitle = `MCP: ${m.serverName} · ${openFolder.name}`;
        cardLine1 = `地址/命令: ${m.commandOrUrl || "(无)"}`;
        cardLine2 = `配置: ${shortenHome(m.configFile)}（仅移除此条，保留其他配置）`;
      } else {
        const s = cur.item;
        const linkLabels = [...new Set(s.linkedBy.map((l) => l.label))];
        const hasParentLink = s.linkedBy.some((l) => l.viaParentDir);
        cardTitle = `Skill: ${s.name} · ${openFolder.name} (${formatBytes(s.sizeBytes)})`;
        if (s.duplicateOf) {
          cardLine1 = `重复副本！勾选执行自动转为软链 ──▶ ${shortenHome(s.duplicateOf)}（不丢技能）`;
        } else if (linkLabels.length > 0) {
          cardLine1 = hasParentLink
            ? `软链共享: ${linkLabels.join("/")} ──▶ ${s.sourceLabel}（目录级软链，共用同一份）`
            : `软链共享: ${s.sourceLabel} ──▶ ${linkLabels.join("·")}（共 ${linkLabels.length + 1} 处共用）`;
        } else {
          cardLine1 = "独立实体技能 · 勾选后移入系统废纸篓（随时可还原）";
        }
        cardLine2 = `实体源: ${shortenHome(s.realDir)}`;
      }

      const rightLines = [
        "",
        c.bold(truncateVisual(cardTitle, textMax)),
        truncateVisual(cardLine1, textMax),
        c.dim(
          truncateVisual(
            res ? `${res.ok ? "✓ 已完成" : "✗ 失败"} · ${res.message}` : cardLine2,
            textMax
          )
        ),
        "",
        statusLine,
        "",
      ];
      const blankSlot = "              ";
      for (let i = 0; i < 7; i++) {
        const left = fallbackLogo ? (fallbackLogo[i] ?? blankSlot) : blankSlot;
        lines.push(`  ${left}   ${rightLines[i] ?? ""}`);
      }
    } else {
      for (let i = 0; i < 7; i++) lines.push("");
    }

    lines.push(
      c.dim(
        truncateVisual(
          " ↑↓/jk 移动 · Space 勾选 · a 全选 · Enter 清理/去重 · ←/Backspace/Esc 返回目录列表",
          cols - 1
        )
      )
    );

    process.stdout.write(
      clearTerminalImagesSeq(imageProtocol) +
        "\x1b[H\x1b[2J" +
        lines.join("\n") +
        (pngSeq ?? "")
    );
  };

  return new Promise<ActionResult[]>((resolve) => {
    const stdin = process.stdin;
    const wasRaw = stdin.isRaw;

    const close = () => {
      stdin.removeListener("keypress", onKey);
      process.stdout.removeListener("resize", render);
      if (stdin.isTTY) stdin.setRawMode(Boolean(wasRaw));
      stdin.pause();
      process.stdout.write(
        clearTerminalImagesSeq(imageProtocol) + "\x1b[?25h\x1b[?1049l"
      );
      resolve([...doneMap.values()]);
    };

    const executeSelectedInFolder = async () => {
      if (!openFolder) return;
      const children = getFolderChildren(openFolder);
      const targets = children.filter(
        (ch) => selected.has(ch.id) && !doneMap.has(ch.id)
      );
      let ok = 0;
      let fail = 0;
      let freed = 0;

      for (let i = 0; i < targets.length; i++) {
        const ch = targets[i];
        const label = ch.kind === "mcp" ? ch.item.serverName : ch.item.name;
        busyMsg = `正在处理 (${i + 1}/${targets.length}): ${label}...`;
        render();
        const res =
          ch.kind === "mcp"
            ? await removeMcpItem(ch.item)
            : await cleanSkillItem(ch.item, options);
        doneMap.set(ch.id, res);
        selected.delete(ch.id);
        if (res.ok) {
          ok++;
          freed += res.freedBytes;
        } else {
          fail++;
        }
      }

      busyMsg = null;
      banner =
        fail === 0
          ? c.green(
              `✓ 已完成 ${ok} 项${
                freed > 0 ? `（释放 ${formatBytes(freed)}，已入废纸篓）` : ""
              }`
            )
          : c.yellow(`完成 ${ok} 项，失败 ${fail} 项`);
      render();
    };

    const onKey = (_str: string, key: readline.Key) => {
      if (!key || busyMsg) return;
      if (key.ctrl && key.name === "c") {
        close();
        return;
      }

      if (confirming) {
        confirming = false;
        if (key.name === "y") void executeSelectedInFolder();
        else {
          banner = c.dim("已取消。");
          render();
        }
        return;
      }

      banner = null;

      // LEVEL 1 keys
      if (!openFolder) {
        const vis = getVisibleFolders();
        if (key.name === "q" || key.name === "escape") {
          close();
          return;
        }
        if (key.name === "up" || key.name === "k") {
          if (vis.length > 0) folderCursor = (folderCursor - 1 + vis.length) % vis.length;
          render();
          return;
        }
        if (key.name === "down" || key.name === "j") {
          if (vis.length > 0) folderCursor = (folderCursor + 1) % vis.length;
          render();
          return;
        }
        if (key.name === "tab") {
          activeTab = activeTab === "global" ? "project" : "global";
          folderCursor = 0;
          folderScroll = 0;
          render();
          return;
        }
        if (key.sequence === "1") {
          activeTab = "global";
          folderCursor = 0;
          folderScroll = 0;
          render();
          return;
        }
        if (key.sequence === "2") {
          activeTab = "project";
          folderCursor = 0;
          folderScroll = 0;
          render();
          return;
        }
        if (key.name === "return" || key.name === "right" || key.name === "l") {
          const cur = vis[folderCursor];
          if (cur) {
            openFolder = cur;
            itemCursor = 0;
            itemScroll = 0;
            selected.clear();
            render();
          }
        }
        return;
      }

      // LEVEL 2 keys
      const children = getFolderChildren(openFolder);
      if (
        key.name === "escape" ||
        key.name === "backspace" ||
        key.name === "left" ||
        key.name === "h"
      ) {
        openFolder = null;
        selected.clear();
        render();
        return;
      }
      if (key.name === "q") {
        close();
        return;
      }
      if (key.name === "up" || key.name === "k") {
        if (children.length > 0) {
          itemCursor = (itemCursor - 1 + children.length) % children.length;
        }
        render();
        return;
      }
      if (key.name === "down" || key.name === "j") {
        if (children.length > 0) {
          itemCursor = (itemCursor + 1) % children.length;
        }
        render();
        return;
      }
      if (key.name === "space") {
        const cur = children[itemCursor];
        if (cur && !doneMap.has(cur.id)) {
          if (selected.has(cur.id)) selected.delete(cur.id);
          else selected.add(cur.id);
        }
        render();
        return;
      }
      if (key.name === "a") {
        const avail = children.filter((ch) => !doneMap.has(ch.id));
        const all = avail.length > 0 && avail.every((ch) => selected.has(ch.id));
        for (const ch of avail) {
          if (all) selected.delete(ch.id);
          else selected.add(ch.id);
        }
        render();
        return;
      }
      if (key.name === "return") {
        const count = children.filter(
          (ch) => selected.has(ch.id) && !doneMap.has(ch.id)
        ).length;
        if (count === 0) {
          banner = c.yellow("请先按空格（Space）勾选要处理的项目。");
        } else {
          confirming = true;
        }
        render();
      }
    };

    process.stdout.write("\x1b[?1049h\x1b[?25l");
    readline.emitKeypressEvents(stdin);
    if (stdin.isTTY) stdin.setRawMode(true);
    stdin.resume();
    stdin.on("keypress", onKey);
    process.stdout.on("resize", render);
    render();
  });
}
