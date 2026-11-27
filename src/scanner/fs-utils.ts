import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export const HOME_DIR = os.homedir();

export function shortenHome(p: string): string {
  if (p === HOME_DIR) return "~";
  if (p.startsWith(HOME_DIR + path.sep)) {
    return "~/" + p.slice(HOME_DIR.length + 1);
  }
  return p;
}

export async function pathExists(p: string): Promise<boolean> {
  try {
    await fs.lstat(p);
    return true;
  } catch {
    return false;
  }
}

export interface DirStats {
  bytes: number;
  files: number;
  topChildren: number;
  permissionDenied: boolean;
}

/**
 * Fast native `du -sk` batch size query on macOS/Linux (10x-20x faster than Node fs.lstat loops).
 * Returns a Map<resolvedPath, bytes>.
 */
export async function batchDuBytes(paths: string[]): Promise<Map<string, number>> {
  const result = new Map<string, number>();
  if (paths.length === 0) return result;

  if (process.platform === "win32") {
    await Promise.all(
      paths.map(async (p) => {
        const st = await getPathStatsJs(p);
        result.set(p, st.bytes);
      })
    );
    return result;
  }

  // Chunk args to avoid ARG_MAX while maximizing speed
  const CHUNK = 40;
  const chunks: string[][] = [];
  for (let i = 0; i < paths.length; i += CHUNK) {
    chunks.push(paths.slice(i, i + CHUNK));
  }

  await Promise.all(
    chunks.map(async (chunk) => {
      try {
        const { stdout } = await execFileAsync("du", ["-sk", ...chunk], {
          maxBuffer: 8 * 1024 * 1024,
        });
        parseDuOutput(stdout, result);
      } catch (err: any) {
        // `du` exits with code 1 on partial permission errors while still printing valid lines to stdout!
        if (typeof err?.stdout === "string" && err.stdout.length > 0) {
          parseDuOutput(err.stdout, result);
        }
      }
    })
  );

  return result;
}

function parseDuOutput(stdout: string, out: Map<string, number>): void {
  for (const line of stdout.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const tabIdx = line.indexOf("\t");
    if (tabIdx === -1) continue;
    const kb = Number.parseInt(line.slice(0, tabIdx).trim(), 10);
    const p = line.slice(tabIdx + 1);
    if (!Number.isNaN(kb) && p) {
      out.set(p, kb * 1024);
    }
  }
}

/**
 * Single-path native `du -sk` (supports `childrenOnly` + `preserveNames` cleanly).
 */
export async function fastDuPathBytes(
  targetPath: string,
  options?: { childrenOnly?: boolean; preserveNames?: string[] }
): Promise<{ bytes: number; empty: boolean; permissionDenied: boolean }> {
  let rootStat;
  try {
    rootStat = await fs.lstat(targetPath);
  } catch (err: any) {
    return {
      bytes: 0,
      empty: true,
      permissionDenied: err?.code === "EACCES" || err?.code === "EPERM",
    };
  }

  if (!rootStat.isDirectory() || rootStat.isSymbolicLink()) {
    return { bytes: rootStat.size, empty: rootStat.size === 0, permissionDenied: false };
  }

  if (options?.childrenOnly) {
    const preserve = new Set(options.preserveNames ?? []);
    let entries: string[];
    try {
      entries = (await fs.readdir(targetPath)).filter((n) => !preserve.has(n));
    } catch (err: any) {
      return {
        bytes: 0,
        empty: true,
        permissionDenied: err?.code === "EACCES" || err?.code === "EPERM",
      };
    }
    if (entries.length === 0) {
      return { bytes: 0, empty: true, permissionDenied: false };
    }
    const childPaths = entries.map((n) => path.join(targetPath, n));
    const map = await batchDuBytes(childPaths);
    let sum = 0;
    for (const v of map.values()) sum += v;
    return { bytes: sum, empty: sum === 0, permissionDenied: false };
  }

  if (process.platform === "win32") {
    const st = await getPathStatsJs(targetPath);
    return {
      bytes: st.bytes,
      empty: st.topChildren === 0 && st.bytes === 0,
      permissionDenied: st.permissionDenied,
    };
  }

  const map = await batchDuBytes([targetPath]);
  const bytes = map.get(targetPath) ?? 0;
  return { bytes, empty: bytes === 0, permissionDenied: false };
}

/**
 * Quick non-recursive check whether a path exists and has at least one non-preserved child.
 */
export async function hasNonEmptyTarget(
  targetPath: string,
  options?: { childrenOnly?: boolean; preserveNames?: string[] }
): Promise<boolean> {
  try {
    const st = await fs.lstat(targetPath);
    if (!st.isDirectory() || st.isSymbolicLink()) return st.size > 0;
    const preserve = new Set(options?.preserveNames ?? []);
    const entries = await fs.readdir(targetPath);
    return entries.some((n) => !preserve.has(n));
  } catch {
    return false;
  }
}

/**
 * Pure JS recursive fallback (used on Windows only).
 */
export async function getPathStatsJs(
  targetPath: string,
  options?: { preserveNames?: string[]; maxDepth?: number }
): Promise<DirStats> {
  const preserve = new Set(options?.preserveNames ?? []);
  const maxDepth = options?.maxDepth ?? 32;
  let bytes = 0;
  let files = 0;
  let topChildren = 0;
  let permissionDenied = false;

  let rootStat;
  try {
    rootStat = await fs.lstat(targetPath);
  } catch (err: any) {
    if (err?.code === "EACCES" || err?.code === "EPERM") permissionDenied = true;
    return { bytes: 0, files: 0, topChildren: 0, permissionDenied };
  }

  if (!rootStat.isDirectory() || rootStat.isSymbolicLink()) {
    return { bytes: rootStat.size, files: 1, topChildren: 1, permissionDenied: false };
  }

  const walk = async (dir: string, depth: number): Promise<void> => {
    if (depth > maxDepth) return;
    let entries;
    try {
      entries = await fs.readdir(dir, { withFileTypes: true });
    } catch (err: any) {
      if (err?.code === "EACCES" || err?.code === "EPERM") permissionDenied = true;
      return;
    }

    const subdirs: string[] = [];
    for (const entry of entries) {
      if (depth === 0 && preserve.has(entry.name)) continue;
      if (depth === 0) topChildren++;
      const full = path.join(dir, entry.name);
      if (entry.isSymbolicLink() || entry.isFile()) {
        try {
          const st = await fs.lstat(full);
          bytes += st.size;
          files++;
        } catch {
          // ignore
        }
      } else if (entry.isDirectory()) {
        subdirs.push(full);
      }
    }

    for (let i = 0; i < subdirs.length; i += 8) {
      await Promise.all(subdirs.slice(i, i + 8).map((d) => walk(d, depth + 1)));
    }
  };

  await walk(targetPath, 0);
  return { bytes, files, topChildren, permissionDenied };
}
