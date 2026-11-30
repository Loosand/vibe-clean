use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use crate::model::{
    CacheGroup, CacheKind, CacheTarget, ClientItem, ClientPath, ContainerKind, DriftStatus,
    McpFamily, McpItem, ScanReport, ScopeKind, SkillContainer, SkillFamily, SkillItem,
    SkillLinkRef, SkillMetadata, SkillOrigin, shorten_home,
};
use crate::provenance::load_lockfile_origins;
use crate::skills_ops::parse_skill_metadata;

#[derive(Clone, Copy)]
struct SafeCacheSpec {
    rel_path: &'static str,
    children_only: bool,
    preserve_names: &'static [&'static str],
}

#[derive(Clone, Copy)]
struct HarnessSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    root_dirs: &'static [&'static str],
    app_support_dirs: &'static [&'static str],
    desktop_apps: &'static [&'static str],
    mcp_config_files: &'static [&'static str],
    skill_dirs: &'static [&'static str],
    safe_caches: &'static [SafeCacheSpec],
}

#[derive(Clone, Copy)]
struct DevCacheSpec {
    id: &'static str,
    name: &'static str,
    summary: &'static str,
    caches: &'static [SafeCacheSpec],
}

const fn sc(rel_path: &'static str) -> SafeCacheSpec {
    SafeCacheSpec {
        rel_path,
        children_only: false,
        preserve_names: &[],
    }
}

const fn sc_children(rel_path: &'static str, preserve_names: &'static [&'static str]) -> SafeCacheSpec {
    SafeCacheSpec {
        rel_path,
        children_only: true,
        preserve_names,
    }
}

const HARNESS_REGISTRY: &[HarnessSpec] = &[
    HarnessSpec {
        id: "codex",
        name: "Codex",
        description: "OpenAI Codex CLI / 桌面端",
        root_dirs: &[".codex"],
        app_support_dirs: &["Codex", "com.openai.codex"],
        desktop_apps: &[],
        mcp_config_files: &[".codex/config.toml"],
        skill_dirs: &[".codex/skills", ".codex/skills/skills"],
        safe_caches: &[
            sc_children(".codex/worktrees", &[".metadata_never_index"]),
            sc(".codex/.tmp"),
            sc(".codex/plugins/*staging*"),
            sc(".codex/plugins/cache"),
            sc(".codex/cache"),
            sc(".codex/logs_2.sqlite"),
            sc(".codex/tmp"),
        ],
    },
    HarnessSpec {
        id: "claude",
        name: "Claude Code",
        description: "Anthropic Claude Code / Desktop",
        root_dirs: &[".claude"],
        app_support_dirs: &["Claude", "Claude-3p"],
        desktop_apps: &[],
        mcp_config_files: &[
            ".claude.json",
            ".claude/settings.json",
            "Library/Application Support/Claude/claude_desktop_config.json",
            "Library/Application Support/Claude-3p/claude_desktop_config.json",
        ],
        skill_dirs: &[".claude/skills"],
        safe_caches: &[
            sc(".claude/plugins/marketplaces"),
            sc(".claude/debug"),
            sc("Library/Application Support/Claude/Cache"),
        ],
    },
    HarnessSpec {
        id: "cursor",
        name: "Cursor",
        description: "Cursor AI 编辑器",
        root_dirs: &[".cursor"],
        app_support_dirs: &["Cursor"],
        desktop_apps: &["Cursor.app"],
        mcp_config_files: &[".cursor/mcp.json"],
        skill_dirs: &[".cursor/skills"],
        safe_caches: &[sc(".cursor/plugins/cache")],
    },
    HarnessSpec {
        id: "antigravity",
        name: "Antigravity",
        description: "Google Antigravity / Gemini",
        root_dirs: &[".gemini", ".antigravity"],
        app_support_dirs: &["Antigravity"],
        desktop_apps: &[],
        mcp_config_files: &[
            ".gemini/antigravity/mcp_config.json",
            ".gemini/settings.json",
        ],
        skill_dirs: &[".gemini/skills", ".gemini/antigravity/skills"],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "agents-shared",
        name: "通用 Agents",
        description: "跨工具共享 Skills 目录 (~/.agents)",
        root_dirs: &[".agents"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[],
        skill_dirs: &[".agents/skills"],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "skills-manager",
        name: "Skills Manager",
        description: "第三方 Skills 管理器",
        root_dirs: &[".skills-manager"],
        app_support_dirs: &["skills-manager"],
        desktop_apps: &[],
        mcp_config_files: &[],
        skill_dirs: &[".skills-manager/skills"],
        safe_caches: &[sc(".skills-manager/cache")],
    },
    HarnessSpec {
        id: "workbuddy",
        name: "WorkBuddy",
        description: "WorkBuddy / CodeBuddy 客户端",
        root_dirs: &[
            ".workbuddy-ai",
            ".workbuddy",
            ".workbuddy-computer-use",
            ".workbuddy-key-fallback",
            ".codebuddy",
        ],
        app_support_dirs: &["WorkBuddy AI", "CodeBuddyExtension"],
        desktop_apps: &["WorkBuddy AI.app", "WorkBuddy.app"],
        mcp_config_files: &[".workbuddy-ai/mcp.json"],
        skill_dirs: &[],
        safe_caches: &[
            sc(".workbuddy-ai/plugins/marketplaces"),
            sc(".workbuddy-ai/connectors-marketplace-sources"),
            sc(".workbuddy-ai/plugins/cache"),
        ],
    },
    HarnessSpec {
        id: "grok",
        name: "Grok",
        description: "Grok CLI / GrokBot",
        root_dirs: &[".grok", ".grokbot"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[],
        skill_dirs: &[],
        safe_caches: &[sc(".grok/marketplace-cache")],
    },
    HarnessSpec {
        id: "pi",
        name: "Pi Agent",
        description: "Pi Coding Agent / Desktop",
        root_dirs: &[".pi", ".pi-desktop"],
        app_support_dirs: &["PI-Desktop"],
        desktop_apps: &[],
        mcp_config_files: &[".pi/agent/mcp.json"],
        skill_dirs: &[".pi/agent/skills"],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "opencode",
        name: "OpenCode",
        description: "OpenCode 终端与桌面端",
        root_dirs: &[".opencode", ".config/opencode"],
        app_support_dirs: &["ai.opencode.desktop"],
        desktop_apps: &[],
        mcp_config_files: &[
            ".config/opencode/opencode.jsonc",
            ".config/opencode/opencode.json",
        ],
        skill_dirs: &[".config/opencode/skills"],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "zed",
        name: "Zed",
        description: "Zed 编辑器",
        root_dirs: &[".config/zed"],
        app_support_dirs: &["Zed"],
        desktop_apps: &[],
        mcp_config_files: &[".config/zed/settings.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "windsurf",
        name: "Windsurf",
        description: "Codeium Windsurf 编辑器",
        root_dirs: &[".windsurf", ".codeium/windsurf"],
        app_support_dirs: &["Windsurf"],
        desktop_apps: &["Windsurf.app"],
        mcp_config_files: &[".codeium/windsurf/mcp_config.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "copilot",
        name: "Copilot CLI",
        description: "GitHub Copilot 命令行",
        root_dirs: &[".copilot"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[".copilot/mcp-config.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "magpie",
        name: "Magpie",
        description: "Magpie 工具",
        root_dirs: &[".config/magpie"],
        app_support_dirs: &[],
        desktop_apps: &["magpie.app"],
        mcp_config_files: &[],
        skill_dirs: &[],
        safe_caches: &[sc(".config/magpie/backups")],
    },
    HarnessSpec {
        id: "kimi-code",
        name: "Kimi Code",
        description: "Kimi Code CLI",
        root_dirs: &[".kimi-code"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[".kimi-code/mcp.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "qwen",
        name: "Qwen Code",
        description: "通义千问 CLI",
        root_dirs: &[".qwen"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[".qwen/settings.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "lingma",
        name: "通义灵码",
        description: "阿里云通义灵码",
        root_dirs: &[".lingma"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "marscode",
        name: "MarsCode / Trae",
        description: "字节 MarsCode / Trae",
        root_dirs: &[".marscode", ".trae"],
        app_support_dirs: &["Trae"],
        desktop_apps: &["Trae.app", "MarsCode.app"],
        mcp_config_files: &[],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "cherrystudio",
        name: "Cherry Studio",
        description: "Cherry Studio 客户端",
        root_dirs: &[".cherrystudio"],
        app_support_dirs: &["CherryStudio"],
        desktop_apps: &["Cherry Studio.app"],
        mcp_config_files: &[],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "kiro",
        name: "Kiro",
        description: "AWS Kiro 编辑器",
        root_dirs: &[".kiro"],
        app_support_dirs: &["Kiro"],
        desktop_apps: &["Kiro.app"],
        mcp_config_files: &[".kiro/settings/mcp.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "roo-cline",
        name: "Roo / Cline",
        description: "VS Code Cline / Roo Code",
        root_dirs: &[".roo", ".cline"],
        app_support_dirs: &[],
        desktop_apps: &[],
        mcp_config_files: &[
            "Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
            "Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/cline_mcp_settings.json",
        ],
        skill_dirs: &[],
        safe_caches: &[],
    },
    HarnessSpec {
        id: "lmstudio",
        name: "LM Studio",
        description: "本地模型客户端",
        root_dirs: &[".lmstudio"],
        app_support_dirs: &["LM Studio"],
        desktop_apps: &["LM Studio.app"],
        mcp_config_files: &[".lmstudio/mcp.json"],
        skill_dirs: &[],
        safe_caches: &[],
    },
];

const DEV_CACHE_REGISTRY: &[DevCacheSpec] = &[
    DevCacheSpec {
        id: "dev-xcode",
        name: "Xcode 构建与模拟器缓存",
        summary: "DerivedData 与模拟器缓存，删除后下次编译会自动重建",
        caches: &[
            sc_children("Library/Developer/Xcode/DerivedData", &[]),
            sc_children("Library/Developer/CoreSimulator/Caches", &[]),
        ],
    },
    DevCacheSpec {
        id: "dev-pnpm",
        name: "pnpm 依赖包缓存",
        summary: "全局 pnpm store，清理后下次 pnpm install 会重新下载所需依赖",
        caches: &[sc("Library/pnpm/store"), sc(".pnpm-store")],
    },
    DevCacheSpec {
        id: "dev-bun",
        name: "Bun 安装缓存",
        summary: "Bun 包下载缓存，清理后下次安装自动重新拉取",
        caches: &[sc(".bun/install/cache")],
    },
    DevCacheSpec {
        id: "dev-npm",
        name: "npm / npx 缓存",
        summary: "npm 下载缓存与 npx 临时包缓存，可随时安全清理",
        caches: &[sc(".npm/_cacache"), sc(".npm/_npx")],
    },
    DevCacheSpec {
        id: "dev-yarn",
        name: "Yarn 缓存",
        summary: "Yarn 全局下载缓存",
        caches: &[sc("Library/Caches/Yarn"), sc(".yarn/cache")],
    },
    DevCacheSpec {
        id: "dev-homebrew",
        name: "Homebrew 下载缓存",
        summary: "brew 安装软件后遗留的安装包缓存，删了完全不影响已装软件",
        caches: &[sc("Library/Caches/Homebrew")],
    },
    DevCacheSpec {
        id: "dev-python",
        name: "Python / uv / pip 缓存",
        summary: "uv 与 pip 的 wheel/包下载缓存，可随时安全清理",
        caches: &[
            sc(".cache/uv"),
            sc("Library/Caches/pip"),
            sc(".cache/pip"),
        ],
    },
    DevCacheSpec {
        id: "dev-go",
        name: "Go 编译缓存",
        summary: "go-build 编译产物缓存，删了不影响源码与已装工具",
        caches: &[sc("Library/Caches/go-build"), sc(".cache/go-build")],
    },
    DevCacheSpec {
        id: "dev-rust",
        name: "Rust / Cargo 缓存",
        summary: "Cargo crate 下载压缩包缓存，不影响已编译项目",
        caches: &[sc(".cargo/registry/cache"), sc(".cargo/git/db")],
    },
    DevCacheSpec {
        id: "dev-browser",
        name: "Playwright / Puppeteer 浏览器",
        summary: "自动化测试下载的无头浏览器内核（常占数 GB），用时会自动重下",
        caches: &[
            sc("Library/Caches/ms-playwright"),
            sc(".cache/ms-playwright"),
            sc(".cache/puppeteer"),
        ],
    },
    DevCacheSpec {
        id: "dev-apple-pkg",
        name: "CocoaPods / SwiftPM 缓存",
        summary: "iOS/macOS 依赖下载缓存",
        caches: &[
            sc("Library/Caches/CocoaPods"),
            sc("Library/Caches/org.swift.swiftpm"),
        ],
    },
    DevCacheSpec {
        id: "dev-jvm",
        name: "Gradle 缓存",
        summary: "Gradle 本地构建缓存",
        caches: &[sc(".gradle/caches")],
    },
];

const SKIP_DOT_DIRS: &[&str] = &[
    ".Trash", ".git", ".ssh", ".gnupg", ".npm", ".npm-global", ".pnpm-store", ".yarn", ".bun",
    ".cargo", ".rustup", ".gradle", ".m2", ".docker", ".cache", ".local", ".config", ".vscode",
    ".android", ".cocoapods", ".swiftpm", ".homebrew", ".gem", ".composer", ".matplotlib",
    ".thumbnails", ".zsh_sessions", ".electron-gyp", ".expo", ".biome", ".ngrok", ".redhat",
    ".storybook", ".wallaby", ".quokka", ".rest-client", ".console-ninja", ".icube-remote-ssh",
];

const SKIP_CONFIG_DIRS: &[&str] = &[
    "git", "gh", "fish", "nvim", "vim", "tmux", "kitty", "ghostty", "alacritty", "wezterm",
    "karabiner", "raycast", "htop", "bat", "fd", "ripgrep", "starship", "yazi", "helix",
    "lazygit", "pip", "uv", "pnpm", "yarn", "npm", "go", "gcloud", "aws", "kube", "docker",
    "configstore", "iterm2", "fontconfig", "gtk-3.0",
];

const PROJECT_SKILL_SUBDIRS: &[(&str, &str)] = &[
    (".agents/skills", ".agents"),
    (".claude/skills", ".claude"),
    (".cursor/skills", ".cursor"),
    (".codex/skills", ".codex"),
    (".gemini/skills", ".gemini"),
    (".opencode/skills", ".opencode"),
    (".windsurf/skills", ".windsurf"),
    (".kiro/skills", ".kiro"),
    (".roo/skills", ".roo"),
    (".cline/skills", ".cline"),
];

const PROJECT_MCP_FILES: &[(&str, &str)] = &[
    (".mcp.json", ".mcp.json"),
    (".cursor/mcp.json", ".cursor/mcp.json"),
    (".vscode/mcp.json", ".vscode/mcp.json"),
    (".claude/settings.local.json", ".claude/settings.local.json"),
    (".codex/config.toml", ".codex/config.toml"),
];

#[derive(Clone)]
struct DeadLauncher {
    bin_path: PathBuf,
    app_name: String,
}

struct DiscoveredHarness {
    id: String,
    name: String,
    root_dirs: Vec<String>,
    mcp_config_files: Vec<String>,
    skill_dirs: Vec<String>,
    safe_caches: Vec<String>,
    extra_paths: Vec<PathBuf>,
    reasons: Vec<String>,
    uninstalled_reason: Option<String>,
}

/// Event pushed from Phase 2 background size hydration to the UI loop.
#[derive(Debug, Clone)]
pub enum SizePatch {
    AiCache { id: String, bytes: u64 },
    DevCache { id: String, bytes: u64 },
    Client { id: String, bytes: u64 },
    Done,
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

fn prettify_name(raw: &str) -> String {
    let clean = raw.trim_start_matches('.');
    clean
        .split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_any_skill_md(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if entry.path().join("SKILL.md").exists() {
            count += 1;
        }
    }
    count
}

fn scan_dead_app_launchers(home: &Path) -> HashMap<String, DeadLauncher> {
    let mut out = HashMap::new();
    let bin_dir = home.join(".local/bin");
    let Ok(entries) = fs::read_dir(bin_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > 4096 {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(app_path) = extract_applications_app_path(&text) {
            if !Path::new(&app_path).exists() {
                let app_name = Path::new(&app_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| app_path.clone());
                out.insert(
                    name.to_lowercase(),
                    DeadLauncher {
                        bin_path: path,
                        app_name,
                    },
                );
            }
        }
    }
    out
}

fn extract_applications_app_path(text: &str) -> Option<String> {
    let needle = "/Applications/";
    let mut rest = text;
    while let Some(idx) = rest.find(needle) {
        let slice = &rest[idx..];
        let end = slice
            .find(['"', '\'', '\n', '\r'])
            .unwrap_or(slice.len());
        let cand = &slice[..end];
        if let Some(app_pos) = cand.find(".app") {
            return Some(cand[..app_pos + 4].to_string());
        }
        rest = &rest[idx + needle.len()..];
    }
    None
}

fn list_installed_mac_apps(home: &Path) -> HashSet<String> {
    let mut installed = HashSet::new();
    for dir in [PathBuf::from("/Applications"), home.join("Applications")] {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".app") {
                    installed.insert(name.to_lowercase());
                }
            }
        }
    }
    installed
}

fn strip_jsonc_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_str = false;
    let mut escape = false;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_str {
            out.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn parse_mcp_file(
    file: &Path,
    icon_id: &str,
    harness_name: &str,
    scope: ScopeKind,
    project_name: Option<String>,
) -> Vec<McpItem> {
    let Ok(raw) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let is_toml = file
        .extension()
        .map(|e| e.eq_ignore_ascii_case("toml"))
        .unwrap_or(false);

    if is_toml {
        let mut current: Option<String> = None;
        let mut cmd = String::new();
        let mut url = String::new();
        let mut disabled = false;

        let flush = |items: &mut Vec<McpItem>,
                     cur: &mut Option<String>,
                     cmd: &mut String,
                     url: &mut String,
                     disabled: &mut bool| {
            if let Some(name) = cur.take() {
                let (transport, target) = if !url.is_empty() {
                    ("http".to_string(), url.clone())
                } else {
                    ("stdio".to_string(), cmd.clone())
                };
                items.push(McpItem {
                    id: format!("mcp:{}:{name}", file.display()),
                    server_name: name,
                    icon_id: icon_id.to_string(),
                    harness_id: icon_id.to_string(),
                    harness_name: harness_name.to_string(),
                    config_file: file.to_path_buf(),
                    disabled: *disabled,
                    transport,
                    command_or_url: target,
                    scope,
                    project_name: project_name.clone(),
                    cleaned: false,
                });
            }
            cmd.clear();
            url.clear();
            *disabled = false;
        };

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let inner = &trimmed[1..trimmed.len() - 1];
                if let Some(rest) = inner.strip_prefix("mcp_servers.") {
                    let server = rest
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .trim_matches('"')
                        .trim_matches('\'')
                        .to_string();
                    if current.as_deref() != Some(server.as_str()) {
                        flush(&mut items, &mut current, &mut cmd, &mut url, &mut disabled);
                        if !server.is_empty() {
                            current = Some(server);
                        }
                    }
                } else {
                    flush(&mut items, &mut current, &mut cmd, &mut url, &mut disabled);
                }
                continue;
            }
            if current.is_some() {
                if let Some((k, v)) = trimmed.split_once('=') {
                    let k = k.trim();
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    match k {
                        "command" => cmd = v.to_string(),
                        "url" | "serverUrl" => url = v.to_string(),
                        "enabled" if v == "false" => disabled = true,
                        "disabled" if v == "true" => disabled = true,
                        _ => {}
                    }
                }
            }
        }
        flush(&mut items, &mut current, &mut cmd, &mut url, &mut disabled);
        return items;
    }

    let cleaned = strip_jsonc_comments(&raw);
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&cleaned) else {
        return items;
    };

    let mut maps: Vec<&serde_json::Map<String, serde_json::Value>> = Vec::new();
    for key in ["mcpServers", "mcp_servers", "servers", "context_servers"] {
        if let Some(m) = val.get(key).and_then(|v| v.as_object()) {
            maps.push(m);
        }
    }
    if let Some(mcp_obj) = val.get("mcp").and_then(|v| v.as_object()) {
        if let Some(srvs) = mcp_obj.get("servers").and_then(|v| v.as_object()) {
            maps.push(srvs);
        } else {
            maps.push(mcp_obj);
        }
    }

    let mut seen = HashSet::new();
    for map in maps {
        for (name, cfg) in map {
            let Some(obj) = cfg.as_object() else {
                continue;
            };
            if !seen.insert(name.clone()) {
                continue;
            }
            let disabled = obj
                .get("disabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || obj
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .map(|e| !e)
                    .unwrap_or(false);
            let url = obj
                .get("url")
                .or_else(|| obj.get("serverUrl"))
                .or_else(|| obj.get("httpUrl"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let command = obj
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let (transport, command_or_url) = if !url.is_empty() {
                (
                    if url.contains("sse") { "sse" } else { "http" }.to_string(),
                    url.to_string(),
                )
            } else if !command.is_empty() {
                let mut full = command.to_string();
                if let Some(args) = obj.get("args").and_then(|v| v.as_array()) {
                    let arg_strs: Vec<&str> = args
                        .iter()
                        .take(3)
                        .filter_map(|a| a.as_str())
                        .collect();
                    if !arg_strs.is_empty() {
                        full.push(' ');
                        full.push_str(&arg_strs.join(" "));
                    }
                }
                ("stdio".to_string(), full)
            } else {
                ("unknown".to_string(), String::new())
            };

            items.push(McpItem {
                id: format!("mcp:{}:{name}", file.display()),
                server_name: name.clone(),
                icon_id: icon_id.to_string(),
                harness_id: icon_id.to_string(),
                harness_name: harness_name.to_string(),
                config_file: file.to_path_buf(),
                disabled,
                transport,
                command_or_url,
                scope,
                project_name: project_name.clone(),
                cleaned: false,
            });
        }
    }

    items
}

fn auto_discover_unknown_harnesses(
    home: &Path,
    claimed_rels: &HashSet<String>,
    dead_launchers: &HashMap<String, DeadLauncher>,
) -> Vec<DiscoveredHarness> {
    let mut candidates: Vec<(PathBuf, String, String)> = Vec::new();

    if let Ok(entries) = fs::read_dir(home) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with('.')
                || SKIP_DOT_DIRS.contains(&name.as_str())
                || claimed_rels.contains(&name)
            {
                continue;
            }
            if entry.path().is_dir() {
                candidates.push((entry.path(), name.clone(), name));
            }
        }
    }

    let cfg_root = home.join(".config");
    if let Ok(entries) = fs::read_dir(&cfg_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || SKIP_CONFIG_DIRS.contains(&name.as_str()) {
                continue;
            }
            let rel = format!(".config/{name}");
            if claimed_rels.contains(&rel) {
                continue;
            }
            if entry.path().is_dir() {
                candidates.push((entry.path(), rel, name));
            }
        }
    }

    let mut found = Vec::new();
    for (full_dir, rel_from_home, raw_name) in candidates {
        let mut skill_dirs = Vec::new();
        let mut mcp_config_files = Vec::new();
        let mut safe_caches = Vec::new();
        let mut reasons = Vec::new();

        for sub in ["skills", "agent/skills", "cli/skills"] {
            let full_sub = full_dir.join(sub);
            let cnt = has_any_skill_md(&full_sub);
            if cnt > 0 {
                skill_dirs.push(format!("{rel_from_home}/{sub}"));
                reasons.push(format!("发现 {cnt} 个 Skills"));
            }
        }

        for mf in [
            "mcp.json",
            ".mcp.json",
            "mcp_config.json",
            "mcp-config.json",
            "agent/mcp.json",
            "cli/config.json",
            "settings.json",
            "config.json",
            "config.toml",
        ] {
            let full_mcp = full_dir.join(mf);
            if !full_mcp.is_file() {
                continue;
            }
            let parsed = parse_mcp_file(&full_mcp, &raw_name, &raw_name, ScopeKind::Global, None);
            if !parsed.is_empty() {
                mcp_config_files.push(format!("{rel_from_home}/{mf}"));
                reasons.push(format!("发现 {} 条 MCP", parsed.len()));
            } else if mf.to_lowercase().contains("mcp") {
                mcp_config_files.push(format!("{rel_from_home}/{mf}"));
                reasons.push(format!("含 {mf}"));
            }
        }

        for sub in [
            "plugins/marketplaces",
            "plugins/cache",
            "marketplace-cache",
            "worktrees",
        ] {
            if full_dir.join(sub).exists() {
                safe_caches.push(format!("{rel_from_home}/{sub}"));
                reasons.push(format!("含 {sub} 缓存"));
            }
        }

        if reasons.is_empty() {
            continue;
        }

        let clean_key = raw_name.trim_start_matches('.').to_lowercase();
        let mut extra_paths = Vec::new();
        let mut uninstalled_reason = None;
        if let Some(dead) = dead_launchers.get(&clean_key) {
            extra_paths.push(dead.bin_path.clone());
            uninstalled_reason = Some(format!("启动脚本指向的 {} 已卸载", dead.app_name));
        }

        found.push(DiscoveredHarness {
            id: format!("auto-{clean_key}"),
            name: prettify_name(&raw_name),
            root_dirs: vec![rel_from_home],
            mcp_config_files,
            skill_dirs,
            safe_caches,
            extra_paths,
            reasons,
            uninstalled_reason,
        });
    }

    found
}

fn expand_glob_rel(home: &Path, rel: &str) -> Vec<PathBuf> {
    if !rel.contains('*') {
        let p = home.join(rel);
        return if p.exists() { vec![p] } else { Vec::new() };
    }
    let rel_path = Path::new(rel);
    let Some(parent_rel) = rel_path.parent() else {
        return Vec::new();
    };
    let Some(pattern) = rel_path.file_name().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let parent = home.join(parent_rel);
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let needle = pattern.trim_matches('*');
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(needle))
        .map(|e| e.path())
        .collect()
}

fn dir_has_children(path: &Path, preserve: &[String]) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        !preserve.iter().any(|p| p == &name)
    })
}

fn du_sk_single(path: &Path) -> u64 {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.is_file() || meta.file_type().is_symlink() {
            return meta.len();
        }
    }
    let Ok(out) = Command::new("du").arg("-sk").arg(path).output() else {
        return 0;
    };
    if !out.status.success() {
        return 0;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

/// Pure-Rust fast recursive size calculation for small directories (skills) — avoids spawning `du`.
fn dir_size_fast(path: &Path, depth: u8) -> u64 {
    if depth > 6 {
        return 0;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(m) = fs::symlink_metadata(&p) {
            if m.is_dir() {
                sum += dir_size_fast(&p, depth + 1);
            } else {
                sum += m.len();
            }
        }
    }
    sum
}

fn discover_project_dirs(home: &Path) -> (Vec<String>, Vec<(String, PathBuf)>) {
    let mut roots_scanned = Vec::new();
    let mut projects = Vec::new();
    let mut seen_real = HashSet::new();

    let mut add_project = |dir: PathBuf| {
        let real = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen_real.insert(real) {
            return;
        }
        // Only treat as AI-relevant project if it has at least one skill subdir or MCP config
        let has_ai = PROJECT_SKILL_SUBDIRS
            .iter()
            .any(|(sub, _)| dir.join(sub).exists())
            || PROJECT_MCP_FILES
                .iter()
                .any(|(f, _)| dir.join(f).is_file());
        if has_ai {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| dir.to_string_lossy().to_string());
            projects.push((name, dir));
        }
    };

    let mut scan_containers: Vec<PathBuf> = Vec::new();
    for rel in ["Projects", "Code", "Workspace", "Developer", "src", "dev"] {
        let p = home.join(rel);
        if p.is_dir() {
            scan_containers.push(p);
        }
    }

    // External SSD / data volumes (skip Macintosh HD / installers)
    if std::env::var_os("VIBECLEAN_SKIP_VOLUMES").is_none() {
        if let Ok(vols) = fs::read_dir("/Volumes") {
            for entry in vols.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if name.starts_with('.')
                    || lower.contains("macintosh")
                    || lower.contains("recovery")
                    || lower.contains("preboot")
                    || lower.contains("com.apple")
                {
                    continue;
                }
                let p = entry.path();
                if p.is_dir() {
                    // Skip tiny read-only DMG mounts by checking writeable / non-app-only
                    if fs::read_dir(&p).is_ok() {
                        scan_containers.push(p);
                    }
                }
            }
        }
    }

    for container in scan_containers {
        roots_scanned.push(shorten_home(&container));
        if let Ok(entries) = fs::read_dir(&container) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "node_modules" || name == "Library" {
                    continue;
                }
                let p = entry.path();
                if p.is_dir() {
                    add_project(p);
                }
            }
        }
    }

    projects.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    (roots_scanned, projects)
}

#[derive(Clone)]
struct RawSkill {
    name: String,
    icon_id: String,
    source_label: String,
    dir: PathBuf,
    real_dir: PathBuf,
    is_symlink: bool,
    via_parent_dir: bool,
    scope: ScopeKind,
    project_name: Option<String>,
    in_git_repo: bool,
    external_git_symlink: bool,
}

fn collect_skills_in_dir(
    skills_dir: &Path,
    icon_id: &str,
    source_label: &str,
    scope: ScopeKind,
    project_name: Option<&str>,
    project_root: Option<&Path>,
    out: &mut Vec<RawSkill>,
) {
    let Ok(parent_meta) = fs::symlink_metadata(skills_dir) else {
        return;
    };
    let parent_is_symlink = parent_meta.file_type().is_symlink();
    let Ok(entries) = fs::read_dir(skills_dir) else {
        return;
    };
    let (in_git_repo, real_proj_root) = match project_root {
        Some(root) => {
            let is_git = root.join(".git").exists();
            let real_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            (is_git, Some(real_root))
        }
        None => (false, None),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let full = entry.path();
        if !full.join("SKILL.md").exists() {
            continue;
        }
        let entry_is_symlink = fs::symlink_metadata(&full)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let real_dir = fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
        let is_symlink = parent_is_symlink || entry_is_symlink || real_dir != full;
        let external_git_symlink = in_git_repo
            && is_symlink
            && real_proj_root
                .as_ref()
                .is_some_and(|root| !real_dir.starts_with(root));
        out.push(RawSkill {
            name,
            icon_id: icon_id.to_string(),
            source_label: source_label.to_string(),
            dir: full,
            real_dir,
            is_symlink,
            via_parent_dir: parent_is_symlink && !entry_is_symlink,
            scope,
            project_name: project_name.map(str::to_string),
            in_git_repo,
            external_git_symlink,
        });
    }
}

fn fold_skills(
    raw: Vec<RawSkill>,
    size_map: &HashMap<PathBuf, u64>,
    meta_map: &HashMap<PathBuf, SkillMetadata>,
) -> Vec<SkillItem> {
    // Group by (scope, project_name, real_dir) so symlinks fold onto the physical master row
    let mut groups: HashMap<(Option<String>, PathBuf), Vec<RawSkill>> = HashMap::new();
    for item in raw {
        groups
            .entry((item.project_name.clone(), item.real_dir.clone()))
            .or_default()
            .push(item);
    }

    let mut folded = Vec::with_capacity(groups.len());
    for ((_proj, _real), mut items) in groups {
        // Pick physical (non-symlink) item first, preferring .agents / 通用 Agents
        items.sort_by_key(|it| {
            let sym_rank = if it.is_symlink { 1 } else { 0 };
            let agents_rank = if it.source_label == ".agents" || it.source_label == "通用 Agents" {
                0
            } else {
                1
            };
            (sym_rank, agents_rank, it.source_label.clone())
        });

        let master = items.remove(0);
        let mut linked_by = Vec::new();
        let mut source_labels = vec![master.source_label.clone()];
        for other in items {
            if !source_labels.contains(&other.source_label) {
                source_labels.push(other.source_label.clone());
            }
            linked_by.push(SkillLinkRef {
                label: other.source_label,
                path: other.dir,
                via_parent_dir: other.via_parent_dir,
            });
        }

        let display_source = if source_labels.len() > 1 {
            source_labels.join(" ⇄ ")
        } else if master.is_symlink {
            let short = shorten_home(&master.real_dir);
            if short.contains(".agents/skills") {
                format!("{} → ~/.agents", master.source_label)
            } else {
                format!("{} (软链)", master.source_label)
            }
        } else {
            master.source_label.clone()
        };

        let size_bytes = size_map.get(&master.real_dir).copied().unwrap_or(0);
        let meta = meta_map
            .get(&master.real_dir)
            .cloned()
            .unwrap_or_default();
        let skill_md_path = master.real_dir.join("SKILL.md");
        folded.push(SkillItem {
            id: format!("skill:{}", master.dir.display()),
            name: master.name,
            icon_id: master.icon_id.clone(),
            harness_id: master.icon_id,
            source_label: master.source_label,
            display_source,
            dir: master.dir,
            real_dir: master.real_dir,
            skill_md_path,
            is_symlink: master.is_symlink,
            size_bytes,
            scope: master.scope,
            project_name: master.project_name,
            in_git_repo: master.in_git_repo,
            external_git_symlink: master.external_git_symlink,
            linked_by,
            duplicate_of: None,
            meta,
            cleaned: false,
        });
    }

    // Mark duplicate physical copies sharing the same (project_name, name)
    let mut by_name: HashMap<(Option<String>, String), Vec<usize>> = HashMap::new();
    for (idx, item) in folded.iter().enumerate() {
        by_name
            .entry((item.project_name.clone(), item.name.clone()))
            .or_default()
            .push(idx);
    }
    for indices in by_name.values() {
        if indices.len() <= 1 {
            continue;
        }
        let canonical_idx = *indices
            .iter()
            .min_by_key(|&&i| {
                let s = &folded[i];
                let a = if s.source_label == ".agents" || s.source_label == "通用 Agents" {
                    0
                } else {
                    1
                };
                (a, if s.is_symlink { 1 } else { 0 }, s.dir.clone())
            })
            .unwrap();
        let canonical_real = folded[canonical_idx].real_dir.clone();
        for &idx in indices {
            if idx != canonical_idx && folded[idx].real_dir != canonical_real {
                folded[idx].duplicate_of = Some(canonical_real.clone());
            }
        }
    }

    folded.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    folded
}

pub fn build_skill_families(
    skills: &[SkillItem],
    project_skills: &[SkillItem],
    lock_origins: &HashMap<String, SkillOrigin>,
) -> Vec<SkillFamily> {
    let mut grouped: HashMap<String, Vec<SkillItem>> = HashMap::new();
    for s in skills.iter().chain(project_skills.iter()) {
        if s.cleaned {
            continue;
        }
        grouped
            .entry(s.name.to_lowercase())
            .or_default()
            .push(s.clone());
    }

    let mut families = Vec::with_capacity(grouped.len());
    for (_, mut instances) in grouped {
        // Prefer global ~/.agents/skills, then any global physical copy, then project .agents
        instances.sort_by_key(|s| {
            let scope_rank = match s.scope {
                ScopeKind::Global => 0,
                ScopeKind::Project => 1,
            };
            let agents_rank = if s.source_label == "通用 Agents" || s.source_label == ".agents" {
                0
            } else {
                1
            };
            let sym_rank = if s.is_symlink { 1 } else { 0 };
            (scope_rank, agents_rank, sym_rank, s.dir.clone())
        });

        let canonical = &instances[0];
        let mut unique_reals: HashSet<PathBuf> = HashSet::new();
        let mut unique_hashes: HashSet<String> = HashSet::new();
        let mut global_reals: HashSet<PathBuf> = HashSet::new();
        let mut global_hashes: HashSet<String> = HashSet::new();
        let mut per_project_reals: HashMap<String, HashSet<PathBuf>> = HashMap::new();
        let mut per_project_hashes: HashMap<String, HashSet<String>> = HashMap::new();
        let mut symlink_count = 0usize;
        let mut total_bytes = 0u64;
        let mut harness_labels: Vec<String> = Vec::new();
        let mut project_labels: Vec<String> = Vec::new();

        for inst in &instances {
            if unique_reals.insert(inst.real_dir.clone()) {
                total_bytes += inst.size_bytes;
                unique_hashes.insert(inst.meta.content_hash.clone());
            }
            if inst.is_symlink {
                symlink_count += 1;
            }
            symlink_count += inst.linked_by.len();

            match inst.scope {
                ScopeKind::Global => {
                    if global_reals.insert(inst.real_dir.clone()) {
                        global_hashes.insert(inst.meta.content_hash.clone());
                    }
                    if !harness_labels.contains(&inst.source_label) {
                        harness_labels.push(inst.source_label.clone());
                    }
                    for l in &inst.linked_by {
                        if !harness_labels.contains(&l.label) {
                            harness_labels.push(l.label.clone());
                        }
                    }
                }
                ScopeKind::Project => {
                    if let Some(proj) = &inst.project_name {
                        if per_project_reals
                            .entry(proj.clone())
                            .or_default()
                            .insert(inst.real_dir.clone())
                        {
                            per_project_hashes
                                .entry(proj.clone())
                                .or_default()
                                .insert(inst.meta.content_hash.clone());
                        }
                        if !project_labels.contains(proj) {
                            project_labels.push(proj.clone());
                        }
                    }
                }
            }
        }

        let physical_count = unique_reals.len();
        let missing_fm = !canonical.meta.has_frontmatter
            || canonical
                .meta
                .description
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty();

        // Clean, zero-contradiction drift boundary:
        // 1. ONLY Global Harness duplicates (2+ global harnesses with separate physical copies) are TRUE DRIFT.
        // 2. Within the SAME project, 2+ physical subdirs (e.g. .agents & .claude) are a GENTLE, non-forced hint
        //    (`ProjectLocalDup`) suggesting an optional in-repo relative symlink.
        // 3. Project physical copies NEVER conflict with Global Harnesses or other projects — they stay self-contained
        //    for Git clones (`ProjectMulti` informational status).
        let global_dup = global_reals.len() > 1;
        let same_project_dup_proj = per_project_reals
            .iter()
            .find(|(_, set)| set.len() > 1)
            .map(|(p, _)| p.clone());

        let status = if global_dup && global_hashes.len() > 1 {
            DriftStatus::Diverged
        } else if global_dup {
            DriftStatus::Duplicate
        } else if let Some(proj) = same_project_dup_proj {
            let same = per_project_hashes
                .get(&proj)
                .map(|h| h.len() <= 1)
                .unwrap_or(true);
            DriftStatus::ProjectLocalDup { same_content: same }
        } else if physical_count > 1 && !project_labels.is_empty() {
            DriftStatus::ProjectMulti {
                same_content: unique_hashes.len() == 1,
            }
        } else if missing_fm {
            DriftStatus::Incomplete
        } else {
            DriftStatus::Unified
        };

        let description = canonical
            .meta
            .description
            .clone()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| canonical.meta.body_preview.clone());

        let origin = lock_origins
            .get(&canonical.name.to_lowercase())
            .cloned()
            .or_else(|| canonical.meta.embedded_origin.clone());

        families.push(SkillFamily {
            name: canonical.name.clone(),
            icon_id: canonical.icon_id.clone(),
            description,
            l1_tokens: canonical.meta.l1_tokens,
            total_bytes,
            canonical_dir: canonical.real_dir.clone(),
            canonical_md: canonical.skill_md_path.clone(),
            status,
            physical_count,
            symlink_count,
            instances,
            harness_labels,
            project_labels,
            origin,
        });
    }

    // Float true global drift first, then gentle project-local hints, then multi-project info, then Unified
    families.sort_by_key(|f| {
        let status_rank = match f.status {
            DriftStatus::Diverged => 0,
            DriftStatus::Duplicate => 1,
            DriftStatus::ProjectLocalDup { .. } => 2,
            DriftStatus::ProjectMulti { same_content: true } => 3,
            DriftStatus::ProjectMulti { same_content: false } => 4,
            DriftStatus::Incomplete => 5,
            DriftStatus::Unified => 6,
        };
        let scope_rank = if f.harness_labels.is_empty() { 1 } else { 0 };
        (status_rank, scope_rank, f.name.to_lowercase())
    });
    families
}

fn build_skill_containers(
    home: &Path,
    raw_global: &[RawSkill],
    project_skills: &[SkillItem],
    projects: &[(String, PathBuf)],
    skill_sizes: &HashMap<PathBuf, u64>,
    meta_map: &HashMap<PathBuf, SkillMetadata>,
    families: &[SkillFamily],
) -> Vec<SkillContainer> {
    let status_by_name: HashMap<String, DriftStatus> = families
        .iter()
        .map(|f| (f.name.to_lowercase(), f.status))
        .collect();

    let mut containers: Vec<SkillContainer> = Vec::new();

    // 1. Harness + Private Vault containers (grouped by source_label / harness)
    let mut harness_groups: HashMap<String, Vec<&RawSkill>> = HashMap::new();
    for raw in raw_global {
        let key = format!("{}:{}", raw.icon_id, raw.source_label);
        harness_groups.entry(key).or_default().push(raw);
    }

    for (_key, raws) in harness_groups {
        let Some(first) = raws.first() else {
            continue;
        };
        let kind = ContainerKind::Harness;
        let id = format!("harness:{}", first.icon_id);

        // Deduplicate within the same harness container by real_dir (e.g. ~/.codex/skills vs ~/.codex/skills/skills)
        let mut seen_real: HashSet<PathBuf> = HashSet::new();
        let mut items: Vec<SkillItem> = Vec::new();
        let mut root_path = first
            .dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.to_path_buf());

        for r in &raws {
            if !seen_real.insert(r.real_dir.clone()) {
                continue;
            }
            if let Some(parent) = r.dir.parent() {
                if parent.to_string_lossy().len() < root_path.to_string_lossy().len() {
                    root_path = parent.to_path_buf();
                }
            }
            let size_bytes = skill_sizes.get(&r.real_dir).copied().unwrap_or(0);
            let meta = meta_map.get(&r.real_dir).cloned().unwrap_or_default();
            let display_source = if r.is_symlink {
                let target_short = shorten_home(&r.real_dir);
                if target_short.contains(".agents/skills") {
                    "软链 ← ~/.agents".to_string()
                } else {
                    format!("软链 ← {target_short}")
                }
            } else {
                r.source_label.clone()
            };
            items.push(SkillItem {
                id: format!("cskill:{}:{}", id, r.dir.display()),
                name: r.name.clone(),
                icon_id: r.icon_id.clone(),
                harness_id: r.icon_id.clone(),
                source_label: r.source_label.clone(),
                display_source,
                dir: r.dir.clone(),
                real_dir: r.real_dir.clone(),
                skill_md_path: r.real_dir.join("SKILL.md"),
                is_symlink: r.is_symlink,
                size_bytes,
                scope: r.scope,
                project_name: None,
                in_git_repo: false,
                external_git_symlink: false,
                linked_by: Vec::new(),
                duplicate_of: None,
                meta,
                cleaned: false,
            });
        }

        items.sort_by_key(|it| {
            let st = status_by_name
                .get(&it.name.to_lowercase())
                .copied()
                .unwrap_or(DriftStatus::Unified);
            let rank = if st.is_true_drift() { 0 } else { 1 };
            (rank, it.name.to_lowercase())
        });

        let total_l1_tokens: usize = items.iter().map(|s| s.meta.l1_tokens).sum();
        let issue_count = items
            .iter()
            .filter(|s| {
                status_by_name
                    .get(&s.name.to_lowercase())
                    .is_some_and(|st| st.is_true_drift())
            })
            .count();

        let subdirs_note = if first.icon_id == "agents-shared" {
            "跨工具单一真实源".to_string()
        } else {
            let sym_n = items.iter().filter(|s| s.is_symlink).count();
            if sym_n > 0 {
                format!("含 {sym_n} 个软链映射")
            } else {
                "独立实体目录".to_string()
            }
        };

        containers.push(SkillContainer {
            id,
            kind,
            icon_id: first.icon_id.clone(),
            title: first.source_label.clone(),
            subtitle: shorten_home(&root_path),
            root_path,
            subdirs_note,
            total_l1_tokens,
            issue_count,
            skills: items,
        });
    }

    // 2. Project directory containers
    let proj_path_map: HashMap<&str, &PathBuf> = projects
        .iter()
        .map(|(name, path)| (name.as_str(), path))
        .collect();
    let mut proj_groups: HashMap<String, Vec<SkillItem>> = HashMap::new();
    for s in project_skills {
        if s.cleaned {
            continue;
        }
        if let Some(proj) = &s.project_name {
            proj_groups.entry(proj.clone()).or_default().push(s.clone());
        }
    }

    for (proj_name, mut items) in proj_groups {
        items.sort_by_key(|it| {
            let st = status_by_name
                .get(&it.name.to_lowercase())
                .copied()
                .unwrap_or(DriftStatus::Unified);
            let rank = if it.duplicate_of.is_some() || st.is_true_drift() {
                0
            } else if matches!(st, DriftStatus::ProjectMulti { .. }) {
                1
            } else {
                2
            };
            (rank, it.name.to_lowercase())
        });

        let root_path = proj_path_map
            .get(proj_name.as_str())
            .map(|p| (*p).clone())
            .unwrap_or_else(|| {
                items
                    .first()
                    .and_then(|s| s.dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()))
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from(&proj_name))
            });

        let mut sub_labels: Vec<String> = Vec::new();
        for it in &items {
            if !sub_labels.contains(&it.source_label) {
                sub_labels.push(it.source_label.clone());
            }
            for l in &it.linked_by {
                if !sub_labels.contains(&l.label) {
                    sub_labels.push(l.label.clone());
                }
            }
        }
        sub_labels.sort();

        let total_l1_tokens: usize = items.iter().map(|s| s.meta.l1_tokens).sum();
        // Project containers ONLY flag external Git symlinks as real issues (in-project duplicates are gentle hints, not errors!)
        let issue_count = items
            .iter()
            .filter(|s| s.external_git_symlink)
            .count();

        containers.push(SkillContainer {
            id: format!("project:{}", root_path.display()),
            kind: ContainerKind::Project,
            icon_id: "project".to_string(),
            title: proj_name.clone(),
            subtitle: shorten_home(&root_path),
            root_path,
            subdirs_note: sub_labels.join(" · "),
            total_l1_tokens,
            issue_count,
            skills: items,
        });
    }

    // Sort: Harness (通用 Agents first, then by skill count desc), then Projects (by skill count desc)
    containers.sort_by(|a, b| {
        let kind_rank = |c: &SkillContainer| match c.kind {
            ContainerKind::Harness => {
                if c.icon_id == "agents-shared" {
                    0
                } else {
                    1
                }
            }
            ContainerKind::Project => 2,
        };
        kind_rank(a)
            .cmp(&kind_rank(b))
            .then_with(|| b.skills.len().cmp(&a.skills.len()))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    containers
}

pub fn build_mcp_families(mcps: &[McpItem], project_mcps: &[McpItem]) -> Vec<McpFamily> {
    let mut grouped: HashMap<String, Vec<McpItem>> = HashMap::new();
    for m in mcps.iter().chain(project_mcps.iter()) {
        if m.cleaned {
            continue;
        }
        grouped
            .entry(m.server_name.to_lowercase())
            .or_default()
            .push(m.clone());
    }

    let mut families = Vec::with_capacity(grouped.len());
    for (_, mut instances) in grouped {
        instances.sort_by_key(|m| {
            (
                if m.scope == ScopeKind::Global { 0 } else { 1 },
                m.harness_name.to_lowercase(),
            )
        });
        let first = &instances[0];
        let unique_cmds: HashSet<&str> = instances
            .iter()
            .map(|m| m.command_or_url.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let any_disabled = instances.iter().any(|m| m.disabled);
        let any_enabled = instances.iter().any(|m| !m.disabled);

        let (has_drift, drift_note) = if unique_cmds.len() > 1 {
            (true, Some("多客户端命令或地址不一致".to_string()))
        } else if any_disabled && any_enabled {
            (true, Some("部分客户端已停用，状态不一致".to_string()))
        } else {
            (false, None)
        };

        families.push(McpFamily {
            server_name: first.server_name.clone(),
            transport: first.transport.clone(),
            command_or_url: first.command_or_url.clone(),
            has_drift,
            drift_note,
            instances,
        });
    }

    families.sort_by_key(|f| {
        (
            if f.has_drift { 0 } else { 1 },
            std::cmp::Reverse(f.instances.len()),
            f.server_name.to_lowercase(),
        )
    });
    families
}

/// Phase 1: Instant metadata + skills scan (~60–100ms). Sizes for large caches/clients start pending.
pub fn run_fast_scan() -> ScanReport {
    let start = Instant::now();
    let home = home_dir();
    let app_support = home.join("Library/Application Support");
    let dead_launchers = scan_dead_app_launchers(&home);
    let installed_apps = list_installed_mac_apps(&home);

    let mut claimed_rels: HashSet<String> = HashSet::new();
    for h in HARNESS_REGISTRY {
        for r in h.root_dirs {
            claimed_rels.insert((*r).to_string());
        }
    }
    let discovered = auto_discover_unknown_harnesses(&home, &claimed_rels, &dead_launchers);

    let mut ai_caches: Vec<CacheGroup> = Vec::new();
    let mut dev_caches: Vec<CacheGroup> = Vec::new();
    let mut clients: Vec<ClientItem> = Vec::new();
    let mut raw_global_skills: Vec<RawSkill> = Vec::new();
    let mut mcps: Vec<McpItem> = Vec::new();

    // 1. Static harnesses
    for h in HARNESS_REGISTRY {
        let mut client_paths: Vec<ClientPath> = Vec::new();
        for r in h.root_dirs {
            let p = home.join(r);
            if p.exists() {
                client_paths.push(ClientPath { path: p, bytes: 0 });
            }
        }
        for app_dir in h.app_support_dirs {
            let p = app_support.join(app_dir);
            if p.exists() {
                client_paths.push(ClientPath { path: p, bytes: 0 });
            }
        }
        let mut uninstalled_reason = None;
        if let Some(dead) = dead_launchers.get(h.id) {
            client_paths.push(ClientPath {
                path: dead.bin_path.clone(),
                bytes: 0,
            });
            uninstalled_reason = Some(format!("启动脚本指向的 {} 已卸载", dead.app_name));
        } else if !h.desktop_apps.is_empty() && !client_paths.is_empty() {
            let any_installed = h
                .desktop_apps
                .iter()
                .any(|a| installed_apps.contains(&a.to_lowercase()));
            if !any_installed {
                uninstalled_reason = Some(format!("未检测到 {}，疑似卸载残留", h.desktop_apps[0]));
            }
        }

        if !client_paths.is_empty() && h.id != "agents-shared" {
            clients.push(ClientItem {
                id: h.id.to_string(),
                icon_id: h.id.to_string(),
                name: h.name.to_string(),
                description: h.description.to_string(),
                paths: client_paths,
                total_bytes: 0,
                size_pending: true,
                auto_discovered: false,
                uninstalled_reason,
                cleaned: false,
            });
        }

        // AI safe caches
        let mut targets = Vec::new();
        for c in h.safe_caches {
            let preserve: Vec<String> = c.preserve_names.iter().map(|s| (*s).to_string()).collect();
            for p in expand_glob_rel(&home, c.rel_path) {
                if c.children_only && !dir_has_children(&p, &preserve) {
                    continue;
                }
                targets.push(CacheTarget {
                    path: p,
                    bytes: 0,
                    children_only: c.children_only,
                    preserve_names: preserve.clone(),
                });
            }
        }
        if !targets.is_empty() {
            ai_caches.push(CacheGroup {
                id: format!("ai-{}", h.id),
                kind: CacheKind::Ai,
                icon_id: h.id.to_string(),
                title: format!("{} 缓存与临时文件", h.name),
                summary: format!("{} 处可安全重建的缓存目录，不影响对话与配置", targets.len()),
                total_bytes: 0,
                size_pending: true,
                targets,
                cleaned: false,
            });
        }

        // Global skills & MCPs
        for sd in h.skill_dirs {
            collect_skills_in_dir(
                &home.join(sd),
                h.id,
                h.name,
                ScopeKind::Global,
                None,
                None,
                &mut raw_global_skills,
            );
        }
        for mf in h.mcp_config_files {
            let p = home.join(mf);
            if p.is_file() {
                mcps.extend(parse_mcp_file(&p, h.id, h.name, ScopeKind::Global, None));
            }
        }
    }

    // 2. Auto-discovered unknown harnesses
    for d in discovered {
        let mut client_paths: Vec<ClientPath> = d
            .root_dirs
            .iter()
            .map(|r| ClientPath {
                path: home.join(r),
                bytes: 0,
            })
            .filter(|cp| cp.path.exists())
            .collect();
        for extra in &d.extra_paths {
            if extra.exists() {
                client_paths.push(ClientPath {
                    path: extra.clone(),
                    bytes: 0,
                });
            }
        }
        if !client_paths.is_empty() {
            clients.push(ClientItem {
                id: d.id.clone(),
                icon_id: d.id.clone(),
                name: d.name.clone(),
                description: format!("自动识别 · {}", d.reasons.join("、")),
                paths: client_paths,
                total_bytes: 0,
                size_pending: true,
                auto_discovered: true,
                uninstalled_reason: d.uninstalled_reason.clone(),
                cleaned: false,
            });
        }

        let mut targets = Vec::new();
        for sc_rel in &d.safe_caches {
            let p = home.join(sc_rel);
            if p.exists() {
                targets.push(CacheTarget {
                    path: p,
                    bytes: 0,
                    children_only: false,
                    preserve_names: Vec::new(),
                });
            }
        }
        if !targets.is_empty() {
            ai_caches.push(CacheGroup {
                id: format!("ai-{}", d.id),
                kind: CacheKind::Ai,
                icon_id: d.id.clone(),
                title: format!("{} 缓存", d.name),
                summary: format!("自动识别的 {} 处可安全重建缓存", targets.len()),
                total_bytes: 0,
                size_pending: true,
                targets,
                cleaned: false,
            });
        }

        for sd in &d.skill_dirs {
            collect_skills_in_dir(
                &home.join(sd),
                &d.id,
                &d.name,
                ScopeKind::Global,
                None,
                None,
                &mut raw_global_skills,
            );
        }
        for mf in &d.mcp_config_files {
            let p = home.join(mf);
            if p.is_file() {
                mcps.extend(parse_mcp_file(&p, &d.id, &d.name, ScopeKind::Global, None));
            }
        }
    }

    // 3. Dev caches
    for dc in DEV_CACHE_REGISTRY {
        let mut targets = Vec::new();
        for c in dc.caches {
            let p = home.join(c.rel_path);
            if !p.exists() {
                continue;
            }
            let preserve: Vec<String> = c.preserve_names.iter().map(|s| (*s).to_string()).collect();
            if c.children_only && !dir_has_children(&p, &preserve) {
                continue;
            }
            targets.push(CacheTarget {
                path: p,
                bytes: 0,
                children_only: c.children_only,
                preserve_names: preserve,
            });
        }
        if !targets.is_empty() {
            dev_caches.push(CacheGroup {
                id: dc.id.to_string(),
                kind: CacheKind::Dev,
                icon_id: dc.id.to_string(),
                title: dc.name.to_string(),
                summary: dc.summary.to_string(),
                total_bytes: 0,
                size_pending: true,
                targets,
                cleaned: false,
            });
        }
    }

    // 4. Project-level skills & MCPs
    let (scanned_project_roots, projects) = discover_project_dirs(&home);
    let mut raw_project_skills = Vec::new();
    let mut project_mcps = Vec::new();
    for (proj_name, proj_dir) in &projects {
        for (sub, label) in PROJECT_SKILL_SUBDIRS {
            let sd = proj_dir.join(sub);
            if sd.exists() {
                collect_skills_in_dir(
                    &sd,
                    "project",
                    label,
                    ScopeKind::Project,
                    Some(proj_name),
                    Some(proj_dir),
                    &mut raw_project_skills,
                );
            }
        }
        for (mf, label) in PROJECT_MCP_FILES {
            let p = proj_dir.join(mf);
            if p.is_file() {
                project_mcps.extend(parse_mcp_file(
                    &p,
                    "project",
                    label,
                    ScopeKind::Project,
                    Some(proj_name.clone()),
                ));
            }
        }
    }

    // 5. Fast single-pass pure-Rust skill sizing + SKILL.md metadata parsing (zero subprocess fork!)
    let mut unique_skill_dirs: Vec<PathBuf> = raw_global_skills
        .iter()
        .chain(raw_project_skills.iter())
        .map(|s| s.real_dir.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    unique_skill_dirs.sort();

    let mut skill_sizes: HashMap<PathBuf, u64> = HashMap::with_capacity(unique_skill_dirs.len());
    let mut meta_map: HashMap<PathBuf, SkillMetadata> = HashMap::with_capacity(unique_skill_dirs.len());
    for dir in &unique_skill_dirs {
        skill_sizes.insert(dir.clone(), dir_size_fast(dir, 0));
        meta_map.insert(dir.clone(), parse_skill_metadata(dir));
    }

    let project_dirs: Vec<PathBuf> = projects.iter().map(|(_, p)| p.clone()).collect();
    let lock_origins = load_lockfile_origins(&project_dirs);

    let skills = fold_skills(raw_global_skills.clone(), &skill_sizes, &meta_map);
    let project_skills = fold_skills(raw_project_skills, &skill_sizes, &meta_map);
    let skill_families = build_skill_families(&skills, &project_skills, &lock_origins);
    let skill_containers = build_skill_containers(
        &home,
        &raw_global_skills,
        &project_skills,
        &projects,
        &skill_sizes,
        &meta_map,
        &skill_families,
    );
    let mcp_families = build_mcp_families(&mcps, &project_mcps);

    let global_l1_tokens: usize = skills
        .iter()
        .filter(|s| s.scope == ScopeKind::Global)
        .map(|s| s.meta.l1_tokens)
        .sum();
    let external_git_link_count: usize = project_skills
        .iter()
        .filter(|s| s.external_git_symlink)
        .count();
    let drift_issue_count: usize = skill_families
        .iter()
        .filter(|f| f.status.is_true_drift() || f.instances.iter().any(|i| i.external_git_symlink))
        .count()
        + mcp_families.iter().filter(|m| m.has_drift).count();
    let project_multi_count: usize = skill_families
        .iter()
        .filter(|f| matches!(f.status, DriftStatus::ProjectMulti { .. }))
        .count();

    // Sort uninstalled clients to the top immediately
    sort_clients(&mut clients);

    let mut report = ScanReport {
        sizes_ready: false,
        fast_ms: start.elapsed().as_millis() as u64,
        scanned_project_roots,
        ai_caches,
        dev_caches,
        skills,
        project_skills,
        skill_containers,
        skill_families,
        mcps,
        project_mcps,
        mcp_families,
        clients,
        total_ai_cache_bytes: 0,
        total_dev_cache_bytes: 0,
        total_client_bytes: 0,
        global_l1_tokens,
        drift_issue_count,
        project_multi_count,
        external_git_link_count,
    };
    report.recompute_totals();
    report
}

pub fn sort_clients(clients: &mut [ClientItem]) {
    clients.sort_by(|a, b| {
        b.uninstalled_reason
            .is_some()
            .cmp(&a.uninstalled_reason.is_some())
            .then_with(|| b.total_bytes.cmp(&a.total_bytes))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

enum SizeJob {
    AiCache { id: String, paths: Vec<PathBuf> },
    DevCache { id: String, paths: Vec<PathBuf> },
    Client { id: String, paths: Vec<PathBuf> },
}

/// Phase 2: Multi-threaded background `du -sk` hydration streaming `SizePatch` updates live.
pub fn spawn_size_hydration<F>(report: &ScanReport, emit: F)
where
    F: Fn(SizePatch) + Send + Sync + 'static,
{
    let mut jobs: Vec<SizeJob> = Vec::new();

    // Priority 1: AI caches (fast & immediately visible on landing page)
    for g in &report.ai_caches {
        jobs.push(SizeJob::AiCache {
            id: g.id.clone(),
            paths: g.targets.iter().map(|t| t.path.clone()).collect(),
        });
    }

    // Priority 2: Fast dev caches (put pnpm/bun/xcode at the end so everything else pops in fast)
    let slow_dev = |id: &str| matches!(id, "dev-pnpm" | "dev-bun" | "dev-xcode");
    for g in report.dev_caches.iter().filter(|g| !slow_dev(&g.id)) {
        jobs.push(SizeJob::DevCache {
            id: g.id.clone(),
            paths: g.targets.iter().map(|t| t.path.clone()).collect(),
        });
    }

    // Priority 3: Clients
    for c in &report.clients {
        jobs.push(SizeJob::Client {
            id: c.id.clone(),
            paths: c.paths.iter().map(|p| p.path.clone()).collect(),
        });
    }

    // Priority 4: Slow giant dev caches (pnpm store, bun, xcode)
    for g in report.dev_caches.iter().filter(|g| slow_dev(&g.id)) {
        jobs.push(SizeJob::DevCache {
            id: g.id.clone(),
            paths: g.targets.iter().map(|t| t.path.clone()).collect(),
        });
    }

    let queue = Arc::new(Mutex::new(jobs.into_iter()));
    let emit = Arc::new(emit);

    thread::spawn(move || {
        let workers = 4;
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let q = Arc::clone(&queue);
            let e = Arc::clone(&emit);
            handles.push(thread::spawn(move || loop {
                let job = {
                    let Ok(mut guard) = q.lock() else { break };
                    guard.next()
                };
                let Some(job) = job else { break };
                match job {
                    SizeJob::AiCache { id, paths } => {
                        let bytes: u64 = paths.iter().map(|p| du_sk_single(p)).sum();
                        e(SizePatch::AiCache { id, bytes });
                    }
                    SizeJob::DevCache { id, paths } => {
                        let bytes: u64 = paths.iter().map(|p| du_sk_single(p)).sum();
                        e(SizePatch::DevCache { id, bytes });
                    }
                    SizeJob::Client { id, paths } => {
                        let bytes: u64 = paths.iter().map(|p| du_sk_single(p)).sum();
                        e(SizePatch::Client { id, bytes });
                    }
                }
            }));
        }
        for h in handles {
            let _ = h.join();
        }
        emit(SizePatch::Done);
    });
}
