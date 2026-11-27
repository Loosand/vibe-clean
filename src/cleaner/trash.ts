import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

function uniqueTrashDest(trashDir: string, originalPath: string): string {
  const base = path.basename(originalPath);
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  return path.join(trashDir, `${base}.vibeclean-${stamp}`);
}

/**
 * Safely move a file or directory to the OS Trash (100% reversible).
 * On macOS: uses instant rename into ~/.Trash on same volume, or Finder AppleScript for external volumes.
 */
export async function moveToTrash(
  targetPath: string,
  options?: { permanent?: boolean }
): Promise<string> {
  if (options?.permanent) {
    await fs.rm(targetPath, { recursive: true, force: true });
    return "(permanently deleted)";
  }

  const resolved = path.resolve(targetPath);

  if (process.platform === "darwin") {
    const homeTrash = path.join(os.homedir(), ".Trash");
    // Try atomic rename into ~/.Trash first (instant on APFS/home volume)
    const dest = uniqueTrashDest(homeTrash, resolved);
    try {
      await fs.rename(resolved, dest);
      return dest;
    } catch (err: any) {
      // EXDEV happens when target is on another volume (e.g. /Volumes/ssd)
      if (err?.code === "EXDEV" || err?.code === "EACCES" || err?.code === "EPERM") {
        const escaped = resolved.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
        await execFileAsync("osascript", [
          "-e",
          `tell application "Finder" to delete POSIX file "${escaped}"`,
        ]);
        return "macOS Trash (Finder)";
      }
      throw err;
    }
  }

  // Linux / Freedesktop Trash fallback
  const xdgData =
    process.env.XDG_DATA_HOME || path.join(os.homedir(), ".local", "share");
  const trashFiles = path.join(xdgData, "Trash", "files");
  await fs.mkdir(trashFiles, { recursive: true });
  const dest = uniqueTrashDest(trashFiles, resolved);
  try {
    await fs.rename(resolved, dest);
  } catch (err: any) {
    if (err?.code === "EXDEV") {
      await fs.cp(resolved, dest, { recursive: true });
      await fs.rm(resolved, { recursive: true, force: true });
    } else {
      throw err;
    }
  }
  return dest;
}
