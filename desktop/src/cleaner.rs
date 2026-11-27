use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{CacheGroup, ClientItem, McpItem, SkillItem, shorten_home};

pub fn move_to_trash(target: &Path) -> Result<(), String> {
    if !target.exists() && fs::symlink_metadata(target).is_err() {
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let trash_dir = PathBuf::from(&home).join(".Trash");
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "item".to_string());
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let dest = trash_dir.join(format!("{name}.vibeclean-{ts}"));
            if fs::rename(target, &dest).is_ok() {
                return Ok(());
            }
        }
        // Cross-volume fallback (e.g. /Volumes/ssd -> Finder Trash)
        let escaped = target
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let status = Command::new("osascript")
            .args([
                "-e",
                &format!("tell application \"Finder\" to delete POSIX file \"{escaped}\""),
            ])
            .output()
            .map_err(|e| format!("无法调用废纸篓: {e}"))?;
        if status.status.success() {
            return Ok(());
        }
        return Err(String::from_utf8_lossy(&status.stderr).trim().to_string());
    }

    #[cfg(not(target_os = "macos"))]
    {
        fs::remove_dir_all(target)
            .or_else(|_| fs::remove_file(target))
            .map_err(|e| e.to_string())
    }
}

pub fn clean_cache_group(group: &CacheGroup) -> Result<u64, String> {
    for target in &group.targets {
        if target.children_only {
            if let Ok(entries) = fs::read_dir(&target.path) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if target.preserve_names.iter().any(|p| p == &fname) {
                        continue;
                    }
                    move_to_trash(&entry.path())?;
                }
            }
        } else {
            move_to_trash(&target.path)?;
        }
    }
    Ok(group.total_bytes)
}

pub fn clean_client(client: &ClientItem) -> Result<u64, String> {
    for p in &client.paths {
        move_to_trash(&p.path)?;
    }
    Ok(client.total_bytes)
}

#[allow(dead_code)]
pub fn clean_skill(skill: &SkillItem) -> Result<String, String> {
    move_to_trash(&skill.dir)?;

    if let Some(canonical) = &skill.duplicate_of {
        if !skill.is_symlink {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(canonical, &skill.dir)
                    .map_err(|e| format!("建软链失败: {e}"))?;
            }
            return Ok(format!(
                "已将重复副本移入废纸篓，并软链到 {}",
                shorten_home(canonical)
            ));
        }
    }

    // Remove individual dangling skill symlinks pointing to this physical dir
    for link in &skill.linked_by {
        if link.via_parent_dir {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&link.path) {
            if meta.file_type().is_symlink() {
                let _ = fs::remove_file(&link.path);
            }
        }
    }

    Ok(format!("已将 {} 移入废纸篓", skill.name))
}

pub fn remove_mcp(item: &McpItem) -> Result<String, String> {
    let raw = fs::read_to_string(&item.config_file)
        .map_err(|e| format!("读取配置失败: {e}"))?;

    let is_toml = item
        .config_file
        .extension()
        .map(|e| e.eq_ignore_ascii_case("toml"))
        .unwrap_or(false);

    if is_toml {
        let mut out = Vec::new();
        let mut skipping = false;
        let mut removed = false;
        let prefix1 = format!("[mcp_servers.{}]", item.server_name);
        let prefix2 = format!("[mcp_servers.{}.", item.server_name);
        let prefix3 = format!("[mcp_servers.\"{}\"]", item.server_name);
        let prefix4 = format!("[mcp_servers.\"{}\".", item.server_name);

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if trimmed == prefix1
                    || trimmed.starts_with(&prefix2)
                    || trimmed == prefix3
                    || trimmed.starts_with(&prefix4)
                {
                    skipping = true;
                    removed = true;
                    continue;
                } else {
                    skipping = false;
                }
            }
            if !skipping {
                out.push(line);
            }
        }
        if removed {
            fs::write(&item.config_file, format!("{}\n", out.join("\n").trim_end()))
                .map_err(|e| format!("写入失败: {e}"))?;
            return Ok(format!("已从 {} 移除 {}", shorten_home(&item.config_file), item.server_name));
        }
        return Err("配置中未找到对应 MCP 段落".to_string());
    }

    // Standard JSON removal
    if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
        let mut removed = false;
        for key in ["mcpServers", "mcp_servers", "servers", "context_servers"] {
            if let Some(map) = val.get_mut(key).and_then(|v| v.as_object_mut()) {
                if map.remove(&item.server_name).is_some() {
                    removed = true;
                }
            }
        }
        if let Some(mcp_obj) = val.get_mut("mcp").and_then(|v| v.as_object_mut()) {
            if let Some(srvs) = mcp_obj.get_mut("servers").and_then(|v| v.as_object_mut()) {
                if srvs.remove(&item.server_name).is_some() {
                    removed = true;
                }
            } else if mcp_obj.remove(&item.server_name).is_some() {
                removed = true;
            }
        }
        if removed {
            let pretty = serde_json::to_string_pretty(&val)
                .map_err(|e| format!("序列化失败: {e}"))?;
            fs::write(&item.config_file, format!("{pretty}\n"))
                .map_err(|e| format!("写入失败: {e}"))?;
            return Ok(format!(
                "已从 {} 移除 {}",
                shorten_home(&item.config_file),
                item.server_name
            ));
        }
    }

    Err("无法从该文件移除（可能包含非标准注释）".to_string())
}
