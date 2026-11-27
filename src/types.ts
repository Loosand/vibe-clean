export interface SafeCacheGroup {
  id: string;
  kind: "ai" | "dev";
  harnessId: string;
  harnessName: string;
  title: string;
  summary: string;
  totalBytes: number;
  sizePending?: boolean;
  totalFiles: number;
  targets: {
    path: string;
    bytes: number;
    childrenOnly?: boolean;
    preserveNames?: string[];
  }[];
}

export interface McpItem {
  id: string;
  serverName: string;
  harnessId: string;
  harnessName: string;
  configFile: string;
  disabled: boolean;
  transport: string;
  commandOrUrl: string;
  isMultiClient: boolean;
  scope: "global" | "project";
  projectName?: string;
}

export interface SkillLinkRef {
  harnessId: string;
  label: string;
  path: string;
  /** True when the parent skills/ directory itself is a symlink (e.g. .claude/skills -> ../.agents/skills) */
  viaParentDir: boolean;
}

export interface SkillItem {
  id: string;
  name: string;
  harnessId: string;
  harnessName: string;
  /** Short source label (e.g. ".agents" or "Codex") */
  sourceLabel: string;
  dir: string;
  realDir: string;
  isSymlink: boolean;
  sizeBytes: number;
  scope: "global" | "project";
  projectName?: string;
  /** All symlinked consumers pointing to this exact physical skill */
  linkedBy: SkillLinkRef[];
  /** If another physical copy exists elsewhere, points to canonical path */
  duplicateOf?: string;
}

export interface ClientItem {
  id: string;
  name: string;
  description: string;
  paths: { path: string; sizeBytes: number; fileCount: number }[];
  totalSizeBytes: number;
  sizePending?: boolean;
  totalFiles: number;
  cacheBytes: number;
  mcpCount: number;
  skillCount: number;
  /** True if found via universal fingerprint sniffing instead of static registry */
  autoDiscovered?: boolean;
  /** Non-empty when dead launcher or missing macOS .app proves this is likely an uninstalled leftover */
  uninstalledReason?: string;
}

export interface ScanReport {
  scannedAt: string;
  durationMs: number;
  sizesReady: boolean;
  scannedProjectRoots: string[];
  cacheGroups: SafeCacheGroup[];
  devCacheGroups: SafeCacheGroup[];
  mcps: McpItem[];
  projectMcps: McpItem[];
  skills: SkillItem[];
  projectSkills: SkillItem[];
  clients: ClientItem[];
  totalSafeCacheBytes: number;
  totalDevCacheBytes: number;
  totalClientsBytes: number;
  duplicateSkillCount: number;
}

export interface ActionResult {
  title: string;
  ok: boolean;
  freedBytes: number;
  message: string;
}

export interface SafeCacheRule {
  relPath: string;
  childrenOnly?: boolean;
  preserveNames?: string[];
}

export interface HarnessRule {
  id: string;
  name: string;
  description: string;
  rootDirs: string[];
  appSupportDirs?: string[];
  /** Optional macOS .app names; if this is a desktop-only app and none exist, flag as uninstalled leftover */
  desktopApps?: string[];
  mcpConfigFiles?: string[];
  skillDirs?: string[];
  safeCaches?: SafeCacheRule[];
}
