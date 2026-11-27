import fs from "node:fs/promises";
import path from "node:path";

export interface McpOccurrence {
  serverName: string;
  harnessId: string;
  harnessName: string;
  configFile: string;
  disabled: boolean;
  transport: string;
  commandOrUrl: string;
}

export interface McpParseResult {
  servers: McpOccurrence[];
  isEmptyFile: boolean;
  parseError?: string;
}

function stripJsonc(raw: string): string {
  let out = "";
  let inString = false;
  let escaped = false;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    const next = raw[i + 1];
    if (inString) {
      out += ch;
      if (escaped) {
        escaped = false;
      } else if (ch === "\\") {
        escaped = true;
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"') {
      inString = true;
      out += ch;
      continue;
    }
    if (ch === "/" && next === "/") {
      while (i < raw.length && raw[i] !== "\n") i++;
      out += "\n";
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < raw.length && !(raw[i] === "*" && raw[i + 1] === "/")) i++;
      i++;
      continue;
    }
    out += ch;
  }
  return out.replace(/,\s*([}\]])/g, "$1");
}

function summarizeServerEntry(cfg: Record<string, unknown>): {
  disabled: boolean;
  transport: string;
  commandOrUrl: string;
} {
  const disabled =
    cfg.disabled === true || cfg.enabled === false || cfg.isActive === false;
  const url =
    (cfg.url as string) ||
    (cfg.serverUrl as string) ||
    (cfg.httpUrl as string) ||
    (cfg.baseUrl as string) ||
    "";
  const cmd = cfg.command;
  const args = Array.isArray(cfg.args) ? cfg.args.map(String) : [];

  let commandOrUrl = "";
  if (url) {
    commandOrUrl = String(url);
  } else if (Array.isArray(cmd)) {
    commandOrUrl = cmd.map(String).join(" ");
  } else if (typeof cmd === "string") {
    commandOrUrl = args.length ? `${cmd} ${args.slice(0, 3).join(" ")}` : cmd;
  }

  const transport =
    typeof cfg.type === "string" ? cfg.type : url ? "http" : "stdio";

  return {
    disabled,
    transport,
    commandOrUrl: commandOrUrl.slice(0, 120),
  };
}

function parseTomlMcp(
  raw: string,
  harnessId: string,
  harnessName: string,
  configFile: string
): McpOccurrence[] {
  const servers: McpOccurrence[] = [];
  const lines = raw.split(/\r?\n/);
  let currentServer: string | null = null;
  let currentData: Record<string, unknown> = {};

  const flush = () => {
    if (currentServer) {
      const info = summarizeServerEntry(currentData);
      servers.push({
        serverName: currentServer,
        harnessId,
        harnessName,
        configFile,
        ...info,
      });
    }
    currentServer = null;
    currentData = {};
  };

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;

    const headerMatch = trimmed.match(/^\[([^\]]+)\]$/);
    if (headerMatch) {
      const section = headerMatch[1].trim();
      const mcpMatch = section.match(
        /^(?:mcp_servers|mcpServers)\.["']?([^."']+)["']?$/
      );
      const mcpSubMatch = section.match(
        /^(?:mcp_servers|mcpServers)\.["']?([^."']+)["']?\./
      );
      if (mcpMatch) {
        flush();
        currentServer = mcpMatch[1];
      } else if (mcpSubMatch && mcpSubMatch[1] === currentServer) {
        // 跳过子表（如 env），不接触凭据
      } else {
        flush();
      }
      continue;
    }

    if (currentServer) {
      const kv = trimmed.match(/^([A-Za-z0-9_-]+)\s*=\s*(.+)$/);
      if (!kv) continue;
      const key = kv[1];
      const val = kv[2].trim();
      if (key === "command" || key === "url") {
        const strMatch = val.match(/^["'](.*)["']$/);
        if (strMatch) currentData[key] = strMatch[1];
      } else if (key === "enabled") {
        currentData.enabled = val !== "false";
      } else if (key === "disabled") {
        currentData.disabled = val === "true";
      }
    }
  }
  flush();
  return servers;
}

export async function parseMcpConfigFile(
  filePath: string,
  harnessName: string,
  harnessId = harnessName.toLowerCase()
): Promise<McpParseResult> {
  let raw: string;
  try {
    raw = await fs.readFile(filePath, "utf8");
  } catch (err: any) {
    return {
      servers: [],
      isEmptyFile: false,
      parseError: err?.code ?? String(err),
    };
  }

  if (raw.trim().length === 0) {
    return { servers: [], isEmptyFile: true };
  }

  const ext = path.extname(filePath).toLowerCase();
  if (ext === ".toml") {
    return {
      servers: parseTomlMcp(raw, harnessId, harnessName, filePath),
      isEmptyFile: false,
    };
  }

  let data: unknown;
  try {
    data = JSON.parse(stripJsonc(raw));
  } catch (err: any) {
    return {
      servers: [],
      isEmptyFile: false,
      parseError: err?.message ?? "invalid json",
    };
  }

  if (!data || typeof data !== "object" || Array.isArray(data)) {
    return { servers: [], isEmptyFile: false };
  }

  const obj = data as Record<string, any>;
  const servers: McpOccurrence[] = [];

  const collect = (map: unknown) => {
    if (!map || typeof map !== "object" || Array.isArray(map)) return;
    for (const [name, cfg] of Object.entries(map as Record<string, unknown>)) {
      if (!cfg || typeof cfg !== "object" || Array.isArray(cfg)) continue;
      const info = summarizeServerEntry(cfg as Record<string, unknown>);
      servers.push({
        serverName: name,
        harnessId,
        harnessName,
        configFile: filePath,
        ...info,
      });
    }
  };

  collect(obj.mcpServers);
  collect(obj.mcp_servers);
  collect(obj.servers);
  collect(obj.context_servers);
  if (obj.mcp && typeof obj.mcp === "object") {
    if (obj.mcp.servers && typeof obj.mcp.servers === "object") {
      collect(obj.mcp.servers);
    } else {
      collect(obj.mcp);
    }
  }

  return { servers, isEmptyFile: false };
}

/**
 * 精准从 JSON / JSONC / TOML 配置文件中移除单个 MCP 服务条目，保留其他所有配置。
 */
export async function removeMcpServerFromFile(
  filePath: string,
  serverName: string
): Promise<boolean> {
  const raw = await fs.readFile(filePath, "utf8");
  const ext = path.extname(filePath).toLowerCase();

  if (ext === ".toml") {
    const lines = raw.split(/\r?\n/);
    const out: string[] = [];
    let skipping = false;
    let removed = false;
    const escaped = serverName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const targetRe = new RegExp(
      `^\\[(?:mcp_servers|mcpServers)\\.["']?${escaped}["']?(?:\\.|\\])`
    );

    for (const line of lines) {
      const trimmed = line.trim();
      if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
        if (targetRe.test(trimmed)) {
          skipping = true;
          removed = true;
          continue;
        } else {
          skipping = false;
        }
      }
      if (!skipping) out.push(line);
    }

    if (removed) {
      const cleaned = out.join("\n").replace(/\n{3,}/g, "\n\n").trimEnd() + "\n";
      await fs.writeFile(filePath, cleaned, "utf8");
    }
    return removed;
  }

  try {
    const data = JSON.parse(raw);
    let removed = false;
    const containers = [
      data?.mcpServers,
      data?.mcp_servers,
      data?.servers,
      data?.context_servers,
      data?.mcp?.servers,
      data?.mcp,
    ];
    for (const map of containers) {
      if (
        map &&
        typeof map === "object" &&
        Object.prototype.hasOwnProperty.call(map, serverName)
      ) {
        delete map[serverName];
        removed = true;
      }
    }
    if (removed) {
      await fs.writeFile(filePath, JSON.stringify(data, null, 2) + "\n", "utf8");
    }
    return removed;
  } catch {
    // JSONC（带注释）安全块删除
    const escaped = serverName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const keyRe = new RegExp(`([ \\t]*"${escaped}"\\s*:\\s*\\{)`);
    const match = keyRe.exec(raw);
    if (!match || match.index === undefined) return false;

    let idx = match.index + match[0].length - 1;
    let depth = 0;
    let inStr = false;
    let esc = false;
    for (; idx < raw.length; idx++) {
      const ch = raw[idx];
      if (inStr) {
        if (esc) esc = false;
        else if (ch === "\\") esc = true;
        else if (ch === '"') inStr = false;
        continue;
      }
      if (ch === '"') inStr = true;
      else if (ch === "{") depth++;
      else if (ch === "}") {
        depth--;
        if (depth === 0) {
          idx++;
          break;
        }
      }
    }

    while (idx < raw.length && (raw[idx] === " " || raw[idx] === "\t")) idx++;
    if (raw[idx] === ",") idx++;
    if (raw[idx] === "\r") idx++;
    if (raw[idx] === "\n") idx++;

    const updated = raw.slice(0, match.index) + raw.slice(idx);
    await fs.writeFile(filePath, updated, "utf8");
    return true;
  }
}
