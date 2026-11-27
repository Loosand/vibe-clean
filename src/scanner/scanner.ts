import fs from "node:fs/promises";
import path from "node:path";
import { DEV_CACHE_REGISTRY } from "../registry/dev-caches.js";
import { HARNESS_REGISTRY } from "../registry/harnesses.js";
import type {
  ClientItem,
  HarnessRule,
  McpItem,
  SafeCacheGroup,
  ScanReport,
  SkillItem,
  SkillLinkRef,
} from "../types.js";
import {
  autoDiscoverUnknownHarnesses,
  listInstalledMacApps,
  scanDeadAppLaunchers,
} from "./auto-discover.js";
import {
  HOME_DIR,
  batchDuBytes,
  fastDuPathBytes,
  hasNonEmptyTarget,
  pathExists,
  shortenHome,
} from "./fs-utils.js";
import { parseMcpConfigFile } from "./mcp-parser.js";

export interface ScanOptions {
  projectDirs?: string[];
  onProgress?: (msg: string) => void;
}

interface RawSkillEntry {
  name: string;
  harnessId: string;
  harnessName: string;
  sourceLabel: string;
  dir: string;
  realDir: string;
  isSymlink: boolean;
  viaParentDir: boolean;
  scope: "global" | "project";
  projectName?: string;
}

const PROJECT_SKILL_SUBDIRS: { rel: string; harnessId: string; label: string }[] = [
  { rel: ".agents/skills", harnessId: "agents-shared", label: ".agents" },
  { rel: ".claude/skills", harnessId: "claude", label: ".claude" },
  { rel: ".cursor/skills", harnessId: "cursor", label: ".cursor" },
  { rel: ".codex/skills", harnessId: "codex", label: ".codex" },
  { rel: ".pi/skills", harnessId: "pi", label: ".pi" },
  { rel: ".gemini/skills", harnessId: "antigravity", label: ".gemini" },
  { rel: "skills", harnessId: "project", label: "skills" },
];

const PROJECT_MCP_FILES: { rel: string; harnessId: string; label: string }[] = [
  { rel: ".mcp.json", harnessId: "claude", label: ".mcp.json" },
  { rel: ".cursor/mcp.json", harnessId: "cursor", label: ".cursor/mcp.json" },
  { rel: ".codex/config.toml", harnessId: "codex", label: ".codex/config.toml" },
  { rel: ".vscode/mcp.json", harnessId: "copilot", label: ".vscode/mcp.json" },
];

async function resolveRulePaths(relPath: string): Promise<string[]> {
  if (!relPath.includes("*")) {
    const full = path.join(HOME_DIR, relPath);
    return (await pathExists(full)) ? [full] : [];
  }
  const dirPart = path.dirname(relPath);
  const pattern = path.basename(relPath);
  const fullDir = path.join(HOME_DIR, dirPart);
  const regex = new RegExp(
    "^" + pattern.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$"
  );
  try {
    const entries = await fs.readdir(fullDir);
    return entries
      .filter((name) => regex.test(name))
      .map((name) => path.join(fullDir, name));
  } catch {
    return [];
  }
}

async function scanRawSkillsInDir(
  dir: string,
  harnessId: string,
  harnessName: string,
  sourceLabel: string,
  scope: "global" | "project",
  out: RawSkillEntry[],
  projectName?: string
): Promise<void> {
  let parentIsSymlink = false;
  try {
    const st = await fs.lstat(dir);
    if (st.isSymbolicLink()) parentIsSymlink = true;
    else {
      const realParent = await fs.realpath(dir);
      if (path.resolve(dir) !== path.resolve(realParent)) {
        parentIsSymlink = true;
      }
    }
  } catch {
    return;
  }

  let entries;
  try {
    entries = await fs.readdir(dir, { withFileTypes: true });
  } catch {
    return;
  }

  await Promise.all(
    entries.map(async (entry) => {
      if (entry.name.startsWith(".") || entry.name === "skills") return;
      const full = path.join(dir, entry.name);
      const skillMd = path.join(full, "SKILL.md");
      if (!(await pathExists(skillMd))) return;

      let realDir = full;
      try {
        realDir = await fs.realpath(full);
      } catch {
        // ignore
      }
      const entryIsSym = entry.isSymbolicLink();
      const isEffectiveSymlink =
        entryIsSym ||
        parentIsSymlink ||
        path.resolve(full) !== path.resolve(realDir);

      out.push({
        name: entry.name,
        harnessId,
        harnessName,
        sourceLabel,
        dir: full,
        realDir,
        isSymlink: isEffectiveSymlink,
        viaParentDir: parentIsSymlink && !entryIsSym,
        scope,
        projectName,
      });
    })
  );
}

function foldSkillsByPhysicalSource(
  raws: RawSkillEntry[],
  sizeMap: Map<string, number>
): SkillItem[] {
  const byReal = new Map<string, RawSkillEntry[]>();
  for (const r of raws) {
    const key = path.resolve(r.realDir);
    const arr = byReal.get(key) ?? [];
    if (!arr.some((x) => path.resolve(x.dir) === path.resolve(r.dir))) {
      arr.push(r);
    }
    byReal.set(key, arr);
  }

  const folded: SkillItem[] = [];
  for (const [realKey, group] of byReal) {
    const physical = group.find((g) => !g.isSymlink);
    const master = physical ?? group[0];
    const sizeBytes = sizeMap.get(realKey) ?? 0;

    const linkedBy: SkillLinkRef[] = [];
    for (const item of group) {
      if (path.resolve(item.dir) === path.resolve(master.dir)) continue;
      if (!linkedBy.some((l) => l.path === item.dir)) {
        linkedBy.push({
          harnessId: item.harnessId,
          label: item.sourceLabel,
          path: item.dir,
          viaParentDir: item.viaParentDir,
        });
      }
    }

    const linkLabels = [...new Set(linkedBy.map((l) => l.label))];
    let displayHarness = master.harnessName;
    if (master.scope === "project" && master.projectName) {
      displayHarness =
        linkLabels.length > 0
          ? `${master.projectName} · ${master.sourceLabel} ⇄ ${linkLabels.join("·")}`
          : `${master.projectName} (${master.sourceLabel})`;
    } else if (linkLabels.length > 0) {
      displayHarness = `${master.sourceLabel} ⇄ ${linkLabels.join("·")}`;
    }

    folded.push({
      id: `skill-${master.scope}-${master.harnessId}-${master.dir}`,
      name: master.name,
      harnessId: master.harnessId,
      harnessName: displayHarness,
      sourceLabel: master.sourceLabel,
      dir: master.dir,
      realDir: realKey,
      isSymlink: !physical,
      sizeBytes,
      scope: master.scope,
      projectName: master.projectName,
      linkedBy,
    });
  }

  return folded;
}

async function isSingleProjectDir(dir: string): Promise<boolean> {
  for (const marker of [".git", ".agents", ".claude", ".cursor", ".mcp.json", "package.json"]) {
    if (await pathExists(path.join(dir, marker))) return true;
  }
  return false;
}

async function discoverProjectDirs(explicitDirs?: string[]): Promise<{
  roots: string[];
  projectPaths: string[];
}> {
  const candidateRoots = new Set<string>();
  const projectPaths = new Set<string>();

  if (explicitDirs && explicitDirs.length > 0) {
    for (const d of explicitDirs) candidateRoots.add(path.resolve(d));
  } else {
    const cwd = process.cwd();
    if (cwd !== HOME_DIR && cwd !== "/") {
      candidateRoots.add(cwd);
    }
    for (const name of ["Projects", "Code", "Developer", "Workspace", "Repos", "src", "work"]) {
      const p = path.join(HOME_DIR, name);
      if (await pathExists(p)) candidateRoots.add(p);
    }
    if (process.platform === "darwin") {
      try {
        const vols = await fs.readdir("/Volumes", { withFileTypes: true });
        for (const v of vols) {
          if (v.name === "Macintosh HD" || v.name.startsWith(".")) continue;
          const vp = path.join("/Volumes", v.name);
          try {
            const items = await fs.readdir(vp);
            const looksLikeDmg =
              items.length <= 6 && items.some((x) => x.endsWith(".app"));
            if (!looksLikeDmg) candidateRoots.add(vp);
          } catch {
            // ignore
          }
        }
      } catch {
        // ignore
      }
    }
  }

  await Promise.all(
    [...candidateRoots].map(async (root) => {
      if (await isSingleProjectDir(root)) projectPaths.add(root);
      let entries;
      try {
        entries = await fs.readdir(root, { withFileTypes: true });
      } catch {
        return;
      }
      for (const e of entries) {
        if (!e.isDirectory() || e.name.startsWith(".")) continue;
        if (
          /-recovery-\d{6,}/i.test(e.name) ||
          /-runtime-checks$/i.test(e.name) ||
          e.name === "node_modules"
        ) {
          continue;
        }
        projectPaths.add(path.join(root, e.name));
      }
    })
  );

  return {
    roots: [...candidateRoots],
    projectPaths: [...projectPaths].sort(),
  };
}

/**
 * 阶段 1：极速元数据扫描（通常 < 200ms！）
 * 立刻发现所有客户端、Skills、MCP、已卸载孤儿、存在哪些缓存目录，并用单次批量 `du` 算完所有 Skills 体积。
 * 大目录体积（客户端总占用、AI 缓存、开发缓存）标记 `sizePending: true`，由阶段 2 在后台渐进填充！
 */
export async function runFastScan(options: ScanOptions = {}): Promise<ScanReport> {
  const start = Date.now();

  const claimedRelPaths = new Set<string>();
  for (const r of HARNESS_REGISTRY) {
    for (const d of r.rootDirs) claimedRelPaths.add(d);
  }

  // Run independent discovery phases completely in parallel!
  const [installedApps, deadLaunchers, projectDisc] = await Promise.all([
    listInstalledMacApps(),
    scanDeadAppLaunchers(),
    discoverProjectDirs(options.projectDirs),
  ]);

  const discovered = await autoDiscoverUnknownHarnesses(
    claimedRelPaths,
    deadLaunchers
  );

  interface UnifiedRule extends HarnessRule {
    autoDiscovered?: boolean;
    extraPaths?: string[];
    uninstalledReason?: string;
  }

  const unifiedRules: UnifiedRule[] = [
    ...HARNESS_REGISTRY,
    ...discovered.map(
      (d): UnifiedRule => ({
        id: d.id,
        name: d.name,
        description: `自动嗅探（${d.discoveryReasons.join(" · ")}）`,
        rootDirs: d.rootDirs,
        mcpConfigFiles: d.mcpConfigFiles,
        skillDirs: d.skillDirs,
        safeCaches: d.safeCaches,
        autoDiscovered: true,
        extraPaths: d.extraPaths,
        uninstalledReason: d.uninstalledReason,
      })
    ),
  ];

  const cacheGroups: SafeCacheGroup[] = [];
  const devCacheGroups: SafeCacheGroup[] = [];
  const rawGlobalMcps: Omit<McpItem, "id" | "isMultiClient">[] = [];
  const projectMcps: McpItem[] = [];
  const rawGlobalSkills: RawSkillEntry[] = [];
  const rawProjectSkills: RawSkillEntry[] = [];
  const clients: ClientItem[] = [];

  // Parallel scan across ALL harnesses + ALL dev caches + ALL projects simultaneously!
  await Promise.all([
    // A. All harnesses metadata
    Promise.all(
      unifiedRules.map(async (rule) => {
        const matchedPaths: { path: string; sizeBytes: number; fileCount: number }[] = [];

        for (const relRoot of rule.rootDirs) {
          const fullRoot = path.join(HOME_DIR, relRoot);
          if (await pathExists(fullRoot)) {
            matchedPaths.push({ path: fullRoot, sizeBytes: 0, fileCount: 0 });
          }
        }
        for (const extra of rule.extraPaths ?? []) {
          if (await pathExists(extra)) {
            matchedPaths.push({ path: extra, sizeBytes: 0, fileCount: 0 });
          }
        }
        if (process.platform === "darwin" && rule.appSupportDirs) {
          for (const sub of rule.appSupportDirs) {
            const fullApp = path.join(HOME_DIR, "Library", "Application Support", sub);
            if (await pathExists(fullApp)) {
              matchedPaths.push({ path: fullApp, sizeBytes: 0, fileCount: 0 });
            }
          }
        }

        // Check safe cache targets existence (no deep walk yet!)
        const targets: SafeCacheGroup["targets"] = [];
        for (const cRule of rule.safeCaches ?? []) {
          const paths = await resolveRulePaths(cRule.relPath);
          for (const full of paths) {
            if (
              await hasNonEmptyTarget(full, {
                childrenOnly: cRule.childrenOnly,
                preserveNames: cRule.preserveNames,
              })
            ) {
              targets.push({
                path: full,
                bytes: 0,
                childrenOnly: cRule.childrenOnly,
                preserveNames: cRule.preserveNames,
              });
            }
          }
        }

        if (targets.length > 0) {
          cacheGroups.push({
            id: `cache-${rule.id}`,
            kind: "ai",
            harnessId: rule.id,
            harnessName: rule.name,
            title: `${rule.name} 缓存与临时文件`,
            summary: `共 ${targets.length} 处可安全重建的缓存/日志，不影响对话与配置`,
            totalBytes: 0,
            sizePending: true,
            totalFiles: 0,
            targets,
          });
        }

        // MCP configs
        let mcpCount = 0;
        for (const relMcp of rule.mcpConfigFiles ?? []) {
          const fullMcp = path.join(HOME_DIR, relMcp);
          if (!(await pathExists(fullMcp))) continue;
          const parsed = await parseMcpConfigFile(fullMcp, rule.name, rule.id);
          for (const s of parsed.servers) {
            rawGlobalMcps.push({
              serverName: s.serverName,
              harnessId: rule.id,
              harnessName: rule.name,
              configFile: fullMcp,
              disabled: s.disabled,
              transport: s.transport,
              commandOrUrl: s.commandOrUrl,
              scope: "global",
            });
            mcpCount++;
          }
        }

        // Skills metadata
        let skillCount = 0;
        for (const relSkill of rule.skillDirs ?? []) {
          const fullSkillDir = path.join(HOME_DIR, relSkill);
          if (!(await pathExists(fullSkillDir))) continue;
          const before = rawGlobalSkills.length;
          await scanRawSkillsInDir(
            fullSkillDir,
            rule.id,
            rule.name,
            rule.name,
            "global",
            rawGlobalSkills
          );
          skillCount += rawGlobalSkills.length - before;
        }

        // Orphaned desktop app check
        let uninstalledReason = rule.uninstalledReason;
        if (
          !uninstalledReason &&
          process.platform === "darwin" &&
          rule.desktopApps &&
          rule.desktopApps.length > 0 &&
          installedApps.size > 0
        ) {
          const anyInstalled = rule.desktopApps.some((app) =>
            installedApps.has(app.toLowerCase())
          );
          if (!anyInstalled) {
            uninstalledReason = `未在 /Applications 检测到 ${rule.desktopApps[0]}（疑似卸载残留）`;
          }
        }

        if (matchedPaths.length > 0 || mcpCount > 0 || skillCount > 0) {
          clients.push({
            id: rule.id,
            name: rule.name,
            description: rule.description,
            paths: matchedPaths,
            totalSizeBytes: 0,
            sizePending: matchedPaths.length > 0,
            totalFiles: 0,
            cacheBytes: 0,
            mcpCount,
            skillCount,
            autoDiscovered: rule.autoDiscovered,
            uninstalledReason,
          });
        }
      })
    ),

    // B. All dev caches existence check (no deep walk yet!)
    Promise.all(
      DEV_CACHE_REGISTRY.map(async (devRule) => {
        const targets: SafeCacheGroup["targets"] = [];
        for (const cRule of devRule.caches) {
          const paths = await resolveRulePaths(cRule.relPath);
          for (const full of paths) {
            if (
              await hasNonEmptyTarget(full, {
                childrenOnly: cRule.childrenOnly,
                preserveNames: cRule.preserveNames,
              })
            ) {
              targets.push({
                path: full,
                bytes: 0,
                childrenOnly: cRule.childrenOnly,
                preserveNames: cRule.preserveNames,
              });
            }
          }
        }
        if (targets.length > 0) {
          devCacheGroups.push({
            id: `devcache-${devRule.id}`,
            kind: "dev",
            harnessId: devRule.id,
            harnessName: devRule.name,
            title: devRule.name,
            summary: devRule.summary,
            totalBytes: 0,
            sizePending: true,
            totalFiles: 0,
            targets,
          });
        }
      })
    ),

    // C. All projects skills + MCPs
    Promise.all(
      projectDisc.projectPaths.map(async (projDir) => {
        const projName = path.basename(projDir);
        await Promise.all([
          ...PROJECT_SKILL_SUBDIRS.map(async (sub) => {
            const fullSub = path.join(projDir, sub.rel);
            if (await pathExists(fullSub)) {
              await scanRawSkillsInDir(
                fullSub,
                sub.harnessId,
                `${projName} (${sub.label})`,
                sub.label,
                "project",
                rawProjectSkills,
                projName
              );
            }
          }),
          ...PROJECT_MCP_FILES.map(async (mf) => {
            const fullMcp = path.join(projDir, mf.rel);
            if (!(await pathExists(fullMcp))) return;
            const parsed = await parseMcpConfigFile(fullMcp, projName, mf.harnessId);
            for (const s of parsed.servers) {
              projectMcps.push({
                id: `pmcp-${projName}-${mf.rel}-${s.serverName}`,
                serverName: s.serverName,
                harnessId: mf.harnessId,
                harnessName: `${projName} (${mf.label})`,
                configFile: fullMcp,
                disabled: s.disabled,
                transport: s.transport,
                commandOrUrl: s.commandOrUrl,
                isMultiClient: false,
                scope: "project",
                projectName: projName,
              });
            }
          }),
        ]);
      })
    ),
  ]);

  // Single ultra-fast batched `du -sk` for ALL skill dirs (~20ms for 300 dirs!)
  const allRealSkillDirs = [
    ...new Set(
      [...rawGlobalSkills, ...rawProjectSkills].map((s) => path.resolve(s.realDir))
    ),
  ];
  const skillSizeMap = await batchDuBytes(allRealSkillDirs);

  const skills = foldSkillsByPhysicalSource(rawGlobalSkills, skillSizeMap);
  const projectSkills = foldSkillsByPhysicalSource(rawProjectSkills, skillSizeMap);

  // Mark multi-client MCPs
  const mcpCountByName = new Map<string, Set<string>>();
  for (const m of rawGlobalMcps) {
    const k = m.serverName.toLowerCase();
    const set = mcpCountByName.get(k) ?? new Set();
    set.add(m.harnessId);
    mcpCountByName.set(k, set);
  }
  const mcps: McpItem[] = rawGlobalMcps.map((m, idx) => ({
    ...m,
    id: `mcp-${idx}`,
    isMultiClient: (mcpCountByName.get(m.serverName.toLowerCase())?.size ?? 0) >= 2,
  }));

  // Mark duplicate physical global skills
  const skillsByName = new Map<string, SkillItem[]>();
  for (const s of skills) {
    const k = s.name.toLowerCase();
    const arr = skillsByName.get(k) ?? [];
    arr.push(s);
    skillsByName.set(k, arr);
  }
  let duplicateSkillCount = 0;
  for (const [, list] of skillsByName) {
    const physicals = list.filter((s) => !s.isSymlink);
    if (physicals.length >= 2) {
      const ordered = [...physicals].sort((a, b) => {
        const score = (dir: string) =>
          dir.includes(`${path.sep}.agents${path.sep}skills`)
            ? 0
            : dir.includes(`${path.sep}.codex${path.sep}skills`)
              ? 1
              : 2;
        return score(a.realDir) - score(b.realDir);
      });
      const canonical = ordered[0];
      for (const extra of ordered.slice(1)) {
        extra.duplicateOf = canonical.realDir;
        duplicateSkillCount++;
      }
    }
  }

  skills.sort((a, b) => {
    if (Boolean(a.duplicateOf) !== Boolean(b.duplicateOf)) {
      return a.duplicateOf ? -1 : 1;
    }
    if ((b.linkedBy.length > 0 ? 1 : 0) !== (a.linkedBy.length > 0 ? 1 : 0)) {
      return b.linkedBy.length - a.linkedBy.length;
    }
    return a.name.localeCompare(b.name);
  });
  projectSkills.sort((a, b) => {
    const pCmp = (a.projectName ?? "").localeCompare(b.projectName ?? "");
    return pCmp !== 0 ? pCmp : a.name.localeCompare(b.name);
  });
  projectMcps.sort((a, b) => {
    const pCmp = (a.projectName ?? "").localeCompare(b.projectName ?? "");
    return pCmp !== 0 ? pCmp : a.serverName.localeCompare(b.serverName);
  });
  clients.sort((a, b) => {
    const ua = a.uninstalledReason ? 1 : 0;
    const ub = b.uninstalledReason ? 1 : 0;
    if (ub !== ua) return ub - ua;
    return a.name.localeCompare(b.name);
  });

  return {
    scannedAt: new Date().toISOString(),
    durationMs: Date.now() - start,
    sizesReady: false,
    scannedProjectRoots: projectDisc.roots.map(shortenHome),
    cacheGroups,
    devCacheGroups,
    mcps,
    projectMcps,
    skills,
    projectSkills,
    clients,
    totalSafeCacheBytes: 0,
    totalDevCacheBytes: 0,
    totalClientsBytes: 0,
    duplicateSkillCount,
  };
}

/**
 * 阶段 2：后台渐进并发计算所有大目录体积（原生 `du -sk` 并发池）。
 * 优先算 AI 缓存（<400ms 完），再算小开发缓存，最后算大客户端和 pnpm/bun store；
 * 每算完一批自动触发 `onUpdate()` 让当前 TUI 实时刷新！
 */
export async function hydrateReportSizes(
  report: ScanReport,
  onUpdate?: () => void
): Promise<void> {
  type Job = () => Promise<void>;
  const jobs: Job[] = [];

  let lastNotify = 0;
  const notify = (force = false) => {
    if (!onUpdate) return;
    const now = Date.now();
    if (force || now - lastNotify >= 150) {
      lastNotify = now;
      onUpdate();
    }
  };

  const recomputeTotals = () => {
    report.cacheGroups.sort((a, b) => b.totalBytes - a.totalBytes);
    report.devCacheGroups.sort((a, b) => b.totalBytes - a.totalBytes);
    report.clients.sort((a, b) => b.totalSizeBytes - a.totalSizeBytes);
    report.totalSafeCacheBytes = report.cacheGroups.reduce((s, g) => s + g.totalBytes, 0);
    report.totalDevCacheBytes = report.devCacheGroups.reduce((s, g) => s + g.totalBytes, 0);
    report.totalClientsBytes = report.clients.reduce((s, cl) => s + cl.totalSizeBytes, 0);
  };

  // Priority 1: AI caches (fast, ~300ms total)
  for (const g of report.cacheGroups) {
    jobs.push(async () => {
      let sum = 0;
      await Promise.all(
        g.targets.map(async (t) => {
          const res = await fastDuPathBytes(t.path, {
            childrenOnly: t.childrenOnly,
            preserveNames: t.preserveNames,
          });
          t.bytes = res.bytes;
          sum += res.bytes;
        })
      );
      g.totalBytes = sum;
      g.sizePending = false;
      recomputeTotals();
      notify();
    });
  }

  // Priority 2: Dev caches (put slower pnpm/bun at end of dev queue so fast ones pop in immediately!)
  const devSorted = [...report.devCacheGroups].sort((a, b) => {
    const slow = (id: string) =>
      id.includes("pnpm") || id.includes("bun") || id.includes("xcode") ? 1 : 0;
    return slow(a.harnessId) - slow(b.harnessId);
  });
  for (const g of devSorted) {
    jobs.push(async () => {
      let sum = 0;
      await Promise.all(
        g.targets.map(async (t) => {
          const res = await fastDuPathBytes(t.path, {
            childrenOnly: t.childrenOnly,
            preserveNames: t.preserveNames,
          });
          t.bytes = res.bytes;
          sum += res.bytes;
        })
      );
      g.totalBytes = sum;
      g.sizePending = false;
      recomputeTotals();
      notify();
    });
  }

  // Priority 3: Client total footprints
  for (const cl of report.clients) {
    jobs.push(async () => {
      let sum = 0;
      await Promise.all(
        cl.paths.map(async (p) => {
          const res = await fastDuPathBytes(p.path);
          p.sizeBytes = res.bytes;
          sum += res.bytes;
        })
      );
      cl.totalSizeBytes = sum;
      cl.sizePending = false;
      recomputeTotals();
      notify();
    });
  }

  // Run worker pool with concurrency 10 (each job uses native C `du -sk`, saturates APFS IOPS cleanly)
  let nextIdx = 0;
  const WORKER_COUNT = Math.min(10, Math.max(1, jobs.length));
  await Promise.all(
    Array.from({ length: WORKER_COUNT }, async () => {
      while (nextIdx < jobs.length) {
        const job = jobs[nextIdx++];
        await job();
      }
    })
  );

  // Drop empty 0-byte cache groups after exact measurement
  report.cacheGroups = report.cacheGroups.filter((g) => g.totalBytes > 0);
  report.devCacheGroups = report.devCacheGroups.filter((g) => g.totalBytes > 0);
  recomputeTotals();
  report.sizesReady = true;
  notify(true);
}

/**
 * Full synchronous-style scan helper (used by --dry-run and --json).
 */
export async function runScan(options: ScanOptions = {}): Promise<ScanReport> {
  const start = Date.now();
  const report = await runFastScan(options);
  await hydrateReportSizes(report);
  report.durationMs = Date.now() - start;
  return report;
}
