import readline from "node:readline";
import { c, formatBytes, padVisual, truncateVisual } from "../ansi.js";
import { renderInlineIcon, renderPixelLogo } from "../icons/pixel-logos.js";
import {
  clearTerminalImagesSeq,
  renderPngAtSeq,
  type ImageProtocol,
} from "../icons/terminal-image.js";
import type { ActionResult } from "../types.js";

export interface ListRow<T> {
  id: string;
  harnessId: string;
  title: string;
  subText: string;
  rightText: string;
  rightColor?: "red" | "yellow" | "cyan" | "green" | "dim";
  cardTitle: string;
  cardLine1: string;
  cardLine2: string;
  sizeBytes?: number;
  defaultChecked?: boolean;
  tab?: string;
  data: T;
}

export interface ListTab {
  key: string;
  label: string;
}

export interface PixelListOptions<T> {
  headerTitle: string;
  headerSubtitle: () => string;
  emptyText: string;
  confirmVerb: string;
  imageProtocol: ImageProtocol;
  tabs?: ListTab[];
  getRows: () => ListRow<T>[];
  subscribe?: (fn: () => void) => () => void;
  onExecute: (row: ListRow<T>) => Promise<ActionResult>;
}

/**
 * 极简中文勾选列表 + 底部 1:1 高清 PNG 图标卡片
 * 支持后台体积渐进刷新且 Kitty PNG 零闪烁！
 */
export async function runPixelList<T>(
  opts: PixelListOptions<T>
): Promise<ActionResult[]> {
  const { tabs, imageProtocol } = opts;
  const selected = new Set<string>();
  const doneMap = new Map<string, ActionResult>();

  // Initialize default selections once from initial rows
  for (const r of opts.getRows()) {
    if (r.defaultChecked) selected.add(r.id);
  }

  let activeTab = tabs?.[0]?.key ?? "";
  let cursor = 0;
  let scroll = 0;
  let confirming = false;
  let busyMsg: string | null = null;
  let banner: string | null = null;
  let lastKittyPngKey = "";

  const colorRight = (text: string, color?: ListRow<T>["rightColor"]) => {
    if (color === "red") return c.red(text);
    if (color === "yellow") return c.yellow(text);
    if (color === "green") return c.green(text);
    if (color === "dim") return c.dim(text);
    return c.cyan(text);
  };

  const render = (forceRedrawImage = false) => {
    const cols = Math.max(76, process.stdout.columns || 100);
    const termRows = Math.max(22, process.stdout.rows || 32);
    const rows = opts.getRows();
    const vis = tabs ? rows.filter((r) => r.tab === activeTab) : rows;

    if (vis.length === 0) {
      cursor = 0;
      scroll = 0;
    } else {
      if (cursor >= vis.length) cursor = vis.length - 1;
      if (cursor < 0) cursor = 0;
    }

    const lines: string[] = [];

    const subtitle = opts.headerSubtitle();
    const truncatedSub = truncateVisual(
      subtitle,
      Math.max(10, cols - opts.headerTitle.length - 6)
    );
    lines.push(
      ` ${c.bold(c.cyan(opts.headerTitle))}  ${c.dim(truncatedSub)}`
    );

    if (tabs && tabs.length > 0) {
      const bar = tabs
        .map((t, i) => {
          const cnt = rows.filter((r) => r.tab === t.key).length;
          const label = ` ${i + 1}:${t.label}(${cnt}) `;
          return t.key === activeTab ? c.inverse(c.bold(label)) : c.dim(label);
        })
        .join(" ");
      lines.push(` ${truncateVisual(bar, cols - 2)}`);
    }

    lines.push(c.gray("─".repeat(cols)));

    const headerLines = tabs ? 3 : 2;
    const footerLines = 10;
    const listHeight = Math.max(5, termRows - headerLines - footerLines);

    if (cursor < scroll) scroll = cursor;
    if (cursor >= scroll + listHeight) scroll = cursor - listHeight + 1;

    const rightW = 13;
    const subW = 28;
    const prefixW = 9;
    const titleW = Math.max(16, cols - prefixW - subW - rightW - 4);

    if (vis.length === 0) {
      lines.push("");
      lines.push(`   ${c.green(opts.emptyText)}`);
      for (let i = 2; i < listHeight; i++) lines.push("");
    } else {
      const slice = vis.slice(scroll, scroll + listHeight);
      for (let i = 0; i < listHeight; i++) {
        const row = slice[i];
        if (!row) {
          lines.push("");
          continue;
        }
        const idx = scroll + i;
        const isCur = idx === cursor;
        const res = doneMap.get(row.id);
        const isSel = selected.has(row.id);

        const ptr = isCur ? c.cyan(c.bold("❯")) : " ";
        const check = res
          ? res.ok
            ? c.green("[✓]")
            : c.red("[!]")
          : isSel
            ? c.cyan("[x]")
            : c.dim("[ ]");

        const icon = renderInlineIcon(row.harnessId);
        const tRaw = padVisual(row.title, titleW, "left");
        const tStr = isCur ? c.bold(c.cyan(tRaw)) : res?.ok ? c.dim(tRaw) : tRaw;
        const sStr = padVisual(row.subText, subW, "left");
        const rStr = padVisual(row.rightText, rightW, "right");

        lines.push(
          ` ${ptr} ${check} ${icon} ${tStr} ${c.dim(sStr)} ${colorRight(
            rStr,
            res?.ok ? "dim" : row.rightColor
          )}`
        );
      }
    }

    lines.push(c.gray("─".repeat(cols)));
    const cardStartRow = lines.length + 1;

    const cur = vis[cursor];
    const activeSel = rows.filter(
      (r) => selected.has(r.id) && !doneMap.has(r.id)
    );
    const selBytes = activeSel.reduce((s, r) => s + (r.sizeBytes ?? 0), 0);

    const statusLine = busyMsg
      ? c.yellow(c.bold(`⏳ ${busyMsg}`))
      : confirming
        ? `${c.bold("确认:")} ${c.green(opts.confirmVerb)} ${c.bold(
            String(activeSel.length)
          )} 项${selBytes > 0 ? ` (${formatBytes(selBytes)})` : ""}？按 ${c.bold(
            c.green("y")
          )} 执行，其他键取消`
        : banner
          ? banner
          : `已勾选 ${c.bold(c.cyan(String(activeSel.length)))} 项${
              selBytes > 0 ? ` · 共 ${c.bold(formatBytes(selBytes))}` : ""
            }  ${c.dim("(移入系统废纸篓，随时可还原)")}`;

    const textMax = Math.max(30, cols - 20);
    let clearImg = "";
    let pngSeq = "";

    if (cur) {
      const pngKey = `${cur.harnessId}:${cardStartRow}`;
      if (imageProtocol === "kitty") {
        if (forceRedrawImage || pngKey !== lastKittyPngKey) {
          clearImg = clearTerminalImagesSeq("kitty");
          pngSeq = renderPngAtSeq("kitty", cur.harnessId, cardStartRow + 1, 3, 5) ?? "";
          lastKittyPngKey = pngKey;
        }
      } else if (imageProtocol === "iterm") {
        pngSeq = renderPngAtSeq("iterm", cur.harnessId, cardStartRow + 1, 3, 5) ?? "";
      }

      const usePixelFallback = imageProtocol === "pixel";
      const fallbackLogo = usePixelFallback ? renderPixelLogo(cur.harnessId) : null;
      const res = doneMap.get(cur.id);
      const rightLines = [
        "",
        c.bold(truncateVisual(cur.cardTitle, textMax)),
        truncateVisual(cur.cardLine1, textMax),
        c.dim(
          truncateVisual(
            res ? `${res.ok ? "✓ 已完成" : "✗ 失败"} · ${res.message}` : cur.cardLine2,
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
      if (imageProtocol === "kitty" && lastKittyPngKey) {
        clearImg = clearTerminalImagesSeq("kitty");
        lastKittyPngKey = "";
      }
      lines.push("");
      lines.push(`  ${statusLine}`);
      for (let i = 2; i < 7; i++) lines.push("");
    }

    const tabHint = tabs ? ` · Tab/1-${tabs.length} 切换标签` : "";
    lines.push(
      c.dim(
        truncateVisual(
          ` ↑↓/jk 移动 · Space 勾选 · a 全选/取消${tabHint} · Enter 执行 · q 返回`,
          cols - 1
        )
      )
    );

    process.stdout.write(clearImg + "\x1b[H\x1b[2J" + lines.join("\n") + pngSeq);
  };

  return new Promise<ActionResult[]>((resolve) => {
    const stdin = process.stdin;
    const wasRaw = stdin.isRaw;

    const onResize = () => render(true);
    const unsubscribe = opts.subscribe ? opts.subscribe(() => render(false)) : undefined;

    const close = () => {
      unsubscribe?.();
      stdin.removeListener("keypress", onKey);
      process.stdout.removeListener("resize", onResize);
      if (stdin.isTTY) stdin.setRawMode(Boolean(wasRaw));
      stdin.pause();
      process.stdout.write(
        clearTerminalImagesSeq(imageProtocol) + "\x1b[?25h\x1b[?1049l"
      );
      resolve([...doneMap.values()]);
    };

    const runSelected = async () => {
      const rows = opts.getRows();
      const targets = rows.filter(
        (r) => selected.has(r.id) && !doneMap.has(r.id)
      );
      let ok = 0;
      let fail = 0;
      let freed = 0;

      for (let i = 0; i < targets.length; i++) {
        const row = targets[i];
        busyMsg = `正在处理 (${i + 1}/${targets.length}): ${row.title}...`;
        render(false);
        const res = await opts.onExecute(row);
        doneMap.set(row.id, res);
        selected.delete(row.id);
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
              `✓ 完成 ${ok} 项${
                freed > 0 ? `，共释放 ${formatBytes(freed)}（已入废纸篓）` : ""
              }`
            )
          : c.yellow(`完成 ${ok} 项，失败 ${fail} 项`);
      render(false);
    };

    const onKey = (_str: string, key: readline.Key) => {
      if (!key || busyMsg) return;
      if (key.ctrl && key.name === "c") {
        close();
        return;
      }

      if (confirming) {
        confirming = false;
        if (key.name === "y") void runSelected();
        else {
          banner = c.dim("已取消。");
          render(false);
        }
        return;
      }

      banner = null;
      const rows = opts.getRows();
      const vis = tabs ? rows.filter((r) => r.tab === activeTab) : rows;

      if (key.name === "q" || key.name === "escape") {
        close();
        return;
      }
      if (key.name === "up" || key.name === "k") {
        if (vis.length > 0) cursor = (cursor - 1 + vis.length) % vis.length;
        render(false);
        return;
      }
      if (key.name === "down" || key.name === "j") {
        if (vis.length > 0) cursor = (cursor + 1) % vis.length;
        render(false);
        return;
      }
      if (key.name === "space") {
        const cur = vis[cursor];
        if (cur && !doneMap.has(cur.id)) {
          if (selected.has(cur.id)) selected.delete(cur.id);
          else selected.add(cur.id);
        }
        render(false);
        return;
      }
      if (key.name === "a") {
        const avail = vis.filter((r) => !doneMap.has(r.id));
        const all = avail.length > 0 && avail.every((r) => selected.has(r.id));
        for (const r of avail) {
          if (all) selected.delete(r.id);
          else selected.add(r.id);
        }
        render(false);
        return;
      }
      if (tabs && tabs.length > 1) {
        if (key.name === "tab") {
          const idx = tabs.findIndex((t) => t.key === activeTab);
          activeTab = tabs[(idx + 1) % tabs.length].key;
          cursor = 0;
          scroll = 0;
          render(false);
          return;
        }
        if (key.sequence && /^[1-9]$/.test(key.sequence)) {
          const t = tabs[Number(key.sequence) - 1];
          if (t) {
            activeTab = t.key;
            cursor = 0;
            scroll = 0;
            render(false);
            return;
          }
        }
      }
      if (key.name === "return") {
        const count = rows.filter(
          (r) => selected.has(r.id) && !doneMap.has(r.id)
        ).length;
        if (count === 0) {
          banner = c.yellow("请先按空格（Space）勾选项目。");
        } else {
          confirming = true;
        }
        render(false);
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
}
