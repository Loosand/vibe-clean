import fs from "node:fs/promises";
import path from "node:path";
import type { SafeCacheRule } from "../types.js";
import { HOME_DIR, pathExists } from "./fs-utils.js";
import { parseMcpConfigFile } from "./mcp-parser.js";

export interface DiscoveredHarness {
  id: string;
  name: string;
  rootDirs: string[];
  mcpConfigFiles: string[];
  skillDirs: string[];
  safeCaches: SafeCacheRule[];
  extraPaths: string[];
  discoveryReasons: string[];
  uninstalledReason?: string;
}

export interface DeadLauncherInfo {
  binPath: string;
  appName: string;
  missingAppPath: string;
  key: string; // normalized lowercase key e.g. "alma"
}

const SKIP_DOT_DIRS = new Set([
  ".Trash",
  ".git",
  ".ssh",
  ".gnupg",
  ".npm",
  ".npm-global",
  ".pnpm-store",
  ".yarn",
  ".bun",
  ".cargo",
  ".rustup",
  ".gradle",
  ".m2",
  ".docker",
  ".cache",
  ".local",
  ".config",
  ".vscode",
  ".android",
  ".cocoapods",
  ".swiftpm",
  ".homebrew",
  ".gem",
  ".composer",
  ".matplotlib",
  ".thumbnails",
  ".zsh_sessions",
  ".electron-gyp",
  ".expo",
  ".biome",
  ".ngrok",
  ".redhat",
  ".storybook",
  ".wallaby",
  ".quokka",
  ".rest-client",
  ".console-ninja",
  ".icube-remote-ssh",
]);

const SKIP_CONFIG_DIRS = new Set([
  "git",
  "gh",
  "fish",
  "nvim",
  "vim",
  "tmux",
  "kitty",
  "ghostty",
  "alacritty",
  "wezterm",
  "karabiner",
  "raycast",
  "htop",
  "bat",
  "fd",
  "ripgrep",
  "starship",
  "yazi",
  "helix",
  "lazygit",
  "pip",
  "uv",
  "pnpm",
  "yarn",
  "npm",
  "go",
  "gcloud",
  "aws",
  "kube",
  "docker",
  "configstore",
  "iterm2",
  "fontconfig",
  "gtk-3.0",
]);

const CANDIDATE_SKILL_SUBDIRS = ["skills", "agent/skills", "cli/skills"];
const CANDIDATE_MCP_FILES = [
  "mcp.json",
  ".mcp.json",
  "mcp_config.json",
  "mcp-config.json",
  "agent/mcp.json",
  "cli/config.json",
  "settings.json",
  "config.json",
  "config.toml",
];
const CANDIDATE_SAFE_CACHES = [
  "plugins/marketplaces",
  "plugins/cache",
  "marketplace-cache",
  "worktrees",
];

function prettifyName(raw: string): string {
  const clean = raw.replace(/^\.+/, "");
  return clean
    .split(/[-_]+/)
    .filter(Boolean)
    .map((p) => p[0].toUpperCase() + p.slice(1))
    .join(" ");
}

async function hasAnySkillMd(skillsDir: string): Promise<number> {
  let entries;
  try {
    entries = await fs.readdir(skillsDir, { withFileTypes: true });
  } catch {
    return 0;
  }
  let count = 0;
  for (const e of entries) {
    if (e.name.startsWith(".")) continue;
    if (await pathExists(path.join(skillsDir, e.name, "SKILL.md"))) {
      count++;
    }
  }
  return count;
}

/**
 * 扫描 ~/.local/bin/* 里的轻量脚本，抓出指向已卸载 /Applications/*.app 的死链启动器（如 alma）
 */
export async function scanDeadAppLaunchers(): Promise<Map<string, DeadLauncherInfo>> {
  const map = new Map<string, DeadLauncherInfo>();
  if (process.platform !== "darwin") return map;

  const binDir = path.join(HOME_DIR, ".local", "bin");
  let entries;
  try {
    entries = await fs.readdir(binDir, { withFileTypes: true });
  } catch {
    return map;
  }

  for (const e of entries) {
    if (e.name.startsWith(".")) continue;
    const full = path.join(binDir, e.name);
    try {
      const st = await fs.lstat(full);
      if (!st.isFile() || st.size > 4096) continue; // only inspect small shell wrapper scripts
      const text = await fs.readFile(full, "utf8");
      const m = text.match(/(\/Applications\/([^/"'\s]+?\.app))/);
      if (!m) continue;
      const appPath = m[1];
      const appName = m[2];
      if (!(await pathExists(appPath))) {
        const key = e.name.toLowerCase();
        map.set(key, {
          binPath: full,
          appName,
          missingAppPath: appPath,
          key,
        });
      }
    } catch {
      // ignore binary or unreadable files
    }
  }

  return map;
}

/**
 * 检查 macOS /Applications 与 ~/Applications 中已安装的 .app 列表
 */
export async function listInstalledMacApps(): Promise<Set<string>> {
  const installed = new Set<string>();
  if (process.platform !== "darwin") return installed;
  for (const dir of ["/Applications", path.join(HOME_DIR, "Applications")]) {
    try {
      const entries = await fs.readdir(dir);
      for (const name of entries) {
        if (name.endsWith(".app")) installed.add(name.toLowerCase());
      }
    } catch {
      // ignore
    }
  }
  return installed;
}

async function inspectUnknownCandidate(
  fullDir: string,
  relFromHome: string,
  rawName: string,
  deadLaunchers: Map<string, DeadLauncherInfo>
): Promise<DiscoveredHarness | null> {
  const skillDirs: string[] = [];
  const mcpConfigFiles: string[] = [];
  const safeCaches: SafeCacheRule[] = [];
  const reasons: string[] = [];

  // 1. Check Skills fingerprint
  for (const sub of CANDIDATE_SKILL_SUBDIRS) {
    const fullSub = path.join(fullDir, sub);
    const cnt = await hasAnySkillMd(fullSub);
    if (cnt > 0) {
      skillDirs.push(path.join(relFromHome, sub));
      reasons.push(`发现 ${cnt} 个 Skills`);
    }
  }

  // 2. Check MCP fingerprint
  for (const mf of CANDIDATE_MCP_FILES) {
    const fullMcp = path.join(fullDir, mf);
    if (!(await pathExists(fullMcp))) continue;
    const isDedicatedMcpName = /mcp/i.test(mf);
    const parsed = await parseMcpConfigFile(fullMcp, rawName);
    if (parsed.servers.length > 0) {
      mcpConfigFiles.push(path.join(relFromHome, mf));
      reasons.push(`发现 ${parsed.servers.length} 条 MCP`);
    } else if (isDedicatedMcpName) {
      mcpConfigFiles.push(path.join(relFromHome, mf));
      reasons.push(`含 ${mf}`);
    }
  }

  // 3. Check Marketplace / Worktree cache fingerprint
  for (const sub of CANDIDATE_SAFE_CACHES) {
    const fullSub = path.join(fullDir, sub);
    if (await pathExists(fullSub)) {
      safeCaches.push({ relPath: path.join(relFromHome, sub) });
      reasons.push(`含 ${sub} 缓存`);
    }
  }

  if (reasons.length === 0) return null;

  const cleanKey = rawName.replace(/^\.+/, "").toLowerCase();
  const dead = deadLaunchers.get(cleanKey);
  const extraPaths: string[] = [];
  let uninstalledReason: string | undefined;

  if (dead) {
    extraPaths.push(dead.binPath);
    uninstalledReason = `启动脚本指向的 ${dead.appName} 已卸载`;
  }

  return {
    id: `auto-${cleanKey}`,
    name: prettifyName(rawName),
    rootDirs: [relFromHome],
    mcpConfigFiles,
    skillDirs,
    safeCaches,
    extraPaths,
    discoveryReasons: reasons,
    uninstalledReason,
  };
}

/**
 * 通用特征指纹嗅探：扫描 ~/.* 与 ~/.config/* 中未被静态规则覆盖的未知 AI 工具
 */
export async function autoDiscoverUnknownHarnesses(
  claimedRelPaths: Set<string>,
  deadLaunchers: Map<string, DeadLauncherInfo>
): Promise<DiscoveredHarness[]> {
  const candidates: { full: string; rel: string; name: string }[] = [];

  // 1. ~/.*
  try {
    const homeEntries = await fs.readdir(HOME_DIR, { withFileTypes: true });
    for (const e of homeEntries) {
      if (!e.isDirectory() || !e.name.startsWith(".")) continue;
      if (SKIP_DOT_DIRS.has(e.name) || claimedRelPaths.has(e.name)) continue;
      candidates.push({
        full: path.join(HOME_DIR, e.name),
        rel: e.name,
        name: e.name,
      });
    }
  } catch {
    // ignore
  }

  // 2. ~/.config/*
  const cfgRoot = path.join(HOME_DIR, ".config");
  try {
    const cfgEntries = await fs.readdir(cfgRoot, { withFileTypes: true });
    for (const e of cfgEntries) {
      if (!e.isDirectory() || e.name.startsWith(".")) continue;
      const rel = `.config/${e.name}`;
      if (SKIP_CONFIG_DIRS.has(e.name) || claimedRelPaths.has(rel)) continue;
      candidates.push({
        full: path.join(cfgRoot, e.name),
        rel,
        name: e.name,
      });
    }
  } catch {
    // ignore
  }

  const found = await Promise.all(
    candidates.map((cand) =>
      inspectUnknownCandidate(cand.full, cand.rel, cand.name, deadLaunchers)
    )
  );

  return found.filter((x): x is DiscoveredHarness => x !== null);
}
