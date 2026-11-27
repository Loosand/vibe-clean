import fs from "node:fs/promises";
import path from "node:path";
import { shortenHome } from "../scanner/fs-utils.js";
import { removeMcpServerFromFile } from "../scanner/mcp-parser.js";
import type {
  ActionResult,
  ClientItem,
  McpItem,
  SafeCacheGroup,
  SkillItem,
} from "../types.js";
import { moveToTrash } from "./trash.js";

export async function cleanCacheGroup(
  group: SafeCacheGroup,
  options?: { permanent?: boolean }
): Promise<ActionResult> {
  let freed = 0;
  let count = 0;
  try {
    for (const target of group.targets) {
      if (target.childrenOnly) {
        const preserve = new Set(target.preserveNames ?? []);
        const entries = await fs.readdir(target.path);
        for (const name of entries) {
          if (preserve.has(name)) continue;
          await moveToTrash(path.join(target.path, name), options);
          count++;
        }
      } else {
        await moveToTrash(target.path, options);
        count++;
      }
      freed += target.bytes;
    }
    return {
      title: group.title,
      ok: true,
      freedBytes: freed,
      message: `已清理 ${count} 处缓存并移入废纸篓`,
    };
  } catch (err: any) {
    return {
      title: group.title,
      ok: false,
      freedBytes: freed,
      message: err?.message ?? String(err),
    };
  }
}

export async function removeMcpItem(item: McpItem): Promise<ActionResult> {
  try {
    const ok = await removeMcpServerFromFile(item.configFile, item.serverName);
    return {
      title: `${item.harnessName} / ${item.serverName}`,
      ok,
      freedBytes: 0,
      message: ok
        ? `已从 ${shortenHome(item.configFile)} 移除`
        : "配置文件中未找到该条目",
    };
  } catch (err: any) {
    return {
      title: `${item.harnessName} / ${item.serverName}`,
      ok: false,
      freedBytes: 0,
      message: err?.message ?? String(err),
    };
  }
}

export async function cleanSkillItem(
  item: SkillItem,
  options?: { permanent?: boolean }
): Promise<ActionResult> {
  try {
    await moveToTrash(item.dir, options);

    // 重复物理副本：原位自动补软链指向主本，不丢技能
    if (item.duplicateOf && !item.isSymlink) {
      await fs.symlink(item.duplicateOf, item.dir, "dir");
      return {
        title: item.name,
        ok: true,
        freedBytes: item.sizeBytes,
        message: `多余副本已进废纸篓，并已自动软链到 ${shortenHome(item.duplicateOf)}`,
      };
    }

    // 同步清理指向此实体的独立单技能软链（不破坏父目录级软链）
    let removedLinks = 0;
    for (const ref of item.linkedBy) {
      if (ref.viaParentDir) continue;
      try {
        const st = await fs.lstat(ref.path);
        if (st.isSymbolicLink()) {
          await fs.unlink(ref.path);
          removedLinks++;
        }
      } catch {
        // ignore
      }
    }

    return {
      title: item.name,
      ok: true,
      freedBytes: item.sizeBytes,
      message:
        removedLinks > 0
          ? `实体已入废纸篓，并同步清理了 ${removedLinks} 条关联软链`
          : `已移入废纸篓 (${shortenHome(item.dir)})`,
    };
  } catch (err: any) {
    return {
      title: item.name,
      ok: false,
      freedBytes: 0,
      message: err?.message ?? String(err),
    };
  }
}

export async function uninstallClientItem(
  client: ClientItem,
  options?: { permanent?: boolean }
): Promise<ActionResult> {
  let freed = 0;
  let moved = 0;
  try {
    for (const p of client.paths) {
      await moveToTrash(p.path, options);
      freed += p.sizeBytes;
      moved++;
    }
    return {
      title: client.name,
      ok: true,
      freedBytes: freed,
      message: `已将 ${moved} 个目录移入废纸篓`,
    };
  } catch (err: any) {
    return {
      title: client.name,
      ok: false,
      freedBytes: freed,
      message: err?.message ?? String(err),
    };
  }
}
