use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cleaner::move_to_trash;
use crate::model::{SkillFamily, SkillMetadata, SkillVersion, shorten_home};

#[derive(Debug, Clone, Copy)]
pub struct SyncTargetSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub rel_skills_dir: &'static str,
    pub note: &'static str,
}

/// Canonical global targets where harnesses read skills.
pub const SYNC_TARGETS: &[SyncTargetSpec] = &[
    SyncTargetSpec {
        id: "agents-shared",
        name: "通用 Agents",
        rel_skills_dir: ".agents/skills",
        note: "~/.agents/skills",
    },
    SyncTargetSpec {
        id: "claude",
        name: "Claude Code",
        rel_skills_dir: ".claude/skills",
        note: "~/.claude/skills",
    },
    SyncTargetSpec {
        id: "codex",
        name: "Codex",
        rel_skills_dir: ".codex/skills",
        note: "~/.codex/skills",
    },
    SyncTargetSpec {
        id: "cursor",
        name: "Cursor",
        rel_skills_dir: ".cursor/skills",
        note: "~/.cursor/skills",
    },
    SyncTargetSpec {
        id: "antigravity",
        name: "Antigravity",
        rel_skills_dir: ".gemini/antigravity/skills",
        note: "~/.gemini/antigravity/skills",
    },
    SyncTargetSpec {
        id: "opencode",
        name: "OpenCode",
        rel_skills_dir: ".config/opencode/skills",
        note: "~/.config/opencode/skills",
    },
];

pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

pub fn snapshots_root(skill_name: &str) -> PathBuf {
    let safe: String = skill_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    home_dir().join(".vibeclean/snapshots").join(safe)
}

/// Fast FNV-1a 64-bit fingerprint for normalized SKILL.md drift detection.
pub fn content_fingerprint(raw: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in raw.trim().bytes() {
        if b == b'\r' {
            continue;
        }
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Estimate L1 discovery token cost (name + description injected at startup).
pub fn estimate_tokens(text: &str) -> usize {
    let mut cjk = 0usize;
    let mut latin = 0usize;
    for ch in text.chars() {
        if (ch as u32) >= 0x2E80 {
            cjk += 1;
        } else {
            latin += 1;
        }
    }
    ((cjk as f32 * 0.7) + (latin as f32 / 3.8)).ceil() as usize
}

/// Parse SKILL.md YAML frontmatter, L1 token cost, hash, and bundled subfiles.
pub fn parse_skill_metadata(skill_dir: &Path) -> SkillMetadata {
    let md_path = skill_dir.join("SKILL.md");
    let raw = fs::read_to_string(&md_path).unwrap_or_default();
    let line_count = raw.lines().count();
    let content_hash = content_fingerprint(&raw);

    let mut meta = SkillMetadata {
        line_count,
        content_hash,
        embedded_origin: crate::provenance::extract_github_from_text(&raw),
        ..Default::default()
    };

    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut body = trimmed;
    if let Some(after_open) = trimmed
        .strip_prefix("---\n")
        .or_else(|| trimmed.strip_prefix("---\r\n"))
    {
        if let Some(end_idx) = after_open.find("\n---") {
            meta.has_frontmatter = true;
            let fm_block = &after_open[..end_idx];
            parse_simple_yaml_frontmatter(fm_block, &mut meta);
            let rest = &after_open[end_idx + 4..];
            body = rest.trim_start_matches(['\r', '\n']);
        }
    }

    let l1_basis = format!(
        "{} {}",
        meta.fm_name.as_deref().unwrap_or(""),
        meta.description.as_deref().unwrap_or("")
    );
    meta.l1_tokens = estimate_tokens(&l1_basis) + 22;

    // Collect concise body preview (first ~240 chars)
    let preview: String = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    meta.body_preview = preview.chars().take(160).collect();

    // Inspect bundled subdirectories (scripts/, references/, assets/, or extra files)
    if let Ok(entries) = fs::read_dir(skill_dir) {
        let mut extras = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "SKILL.md" || name.starts_with('.') {
                continue;
            }
            if entry.path().is_dir() {
                let cnt = fs::read_dir(entry.path())
                    .map(|rd| rd.flatten().count())
                    .unwrap_or(0);
                extras.push(format!("{name}/ ({cnt})"));
            } else {
                extras.push(name);
            }
        }
        extras.sort();
        meta.extra_files = extras;
    }

    meta
}

fn parse_simple_yaml_frontmatter(block: &str, meta: &mut SkillMetadata) {
    let lines: Vec<&str> = block.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if let Some((k, v_raw)) = trimmed.split_once(':') {
            let key = k.trim();
            let mut val = v_raw.trim().to_string();
            // Handle YAML block scalar (| or >) or indented multiline continuation
            if val == "|" || val == ">" || val == "|-" || val == ">-" || val.is_empty() {
                let mut parts = Vec::new();
                i += 1;
                while i < lines.len() {
                    let next = lines[i];
                    if next.starts_with(' ') || next.starts_with('\t') {
                        parts.push(next.trim());
                        i += 1;
                    } else if next.trim().is_empty() {
                        i += 1;
                    } else {
                        break;
                    }
                }
                val = parts.join(" ");
            } else {
                val = val
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim()
                    .to_string();
                i += 1;
            }
            if val.is_empty() {
                continue;
            }
            match key {
                "name" => meta.fm_name = Some(val),
                "description" => meta.description = Some(val),
                "version" => meta.version = Some(val),
                "license" => meta.license = Some(val),
                "compatibility" => meta.compatibility = Some(val),
                _ => {}
            }
        } else {
            i += 1;
        }
    }
}

/// Create a timestamped local snapshot of SKILL.md before mutating or on user request.
pub fn create_snapshot(skill_name: &str, content: &str, note: &str) -> Result<PathBuf, String> {
    let dir = snapshots_root(skill_name);
    fs::create_dir_all(&dir).map_err(|e| format!("创建快照目录失败: {e}"))?;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_note: String = note
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(24)
        .collect();
    let suffix = if safe_note.is_empty() {
        "manual".to_string()
    } else {
        safe_note
    };
    let path = dir.join(format!("{secs}_{suffix}.md"));
    fs::write(&path, content).map_err(|e| format!("写入快照失败: {e}"))?;
    Ok(path)
}

/// Save edited SKILL.md with automatic pre-save snapshot.
pub fn save_skill_md(skill_name: &str, md_path: &Path, new_content: &str) -> Result<(), String> {
    if let Ok(old) = fs::read_to_string(md_path) {
        if old != new_content {
            let _ = create_snapshot(skill_name, &old, "before-edit");
        }
    }
    fs::write(md_path, new_content).map_err(|e| format!("保存失败: {e}"))
}

/// Load version history combining local snapshots (~/.vibeclean/snapshots) + Git history (if inside a repo).
pub fn load_skill_versions(skill_name: &str, skill_dir: &Path) -> Vec<SkillVersion> {
    let mut versions = Vec::new();

    // 1. Local snapshots
    let snap_dir = snapshots_root(skill_name);
    if let Ok(entries) = fs::read_dir(&snap_dir) {
        let mut snaps: Vec<(u64, String, PathBuf)> = Vec::new();
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !fname.ends_with(".md") {
                continue;
            }
            let stem = fname.trim_end_matches(".md");
            let (ts_str, tag) = stem.split_once('_').unwrap_or((stem, "snapshot"));
            let ts = ts_str.parse::<u64>().unwrap_or(0);
            snaps.push((ts, tag.to_string(), e.path()));
        }
        snaps.sort_by(|a, b| b.0.cmp(&a.0));
        for (idx, (ts, tag, path)) in snaps.into_iter().take(20).enumerate() {
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let summary = match tag.as_str() {
                "before-edit" => "编辑前自动备份".to_string(),
                "before-restore" => "回滚前自动备份".to_string(),
                "before-converge" => "全局收敛前备份".to_string(),
                "before-project-link" => "项目内相对软链前备份".to_string(),
                "before-mirror" => "镜像同步覆盖前备份".to_string(),
                "before-materialize" => "外链实体化前备份".to_string(),
                "before-external" => "外部打开前备份".to_string(),
                _ => "手动快照".to_string(),
            };
            versions.push(SkillVersion {
                id: format!("snap:{ts}:{idx}"),
                label: format!("快照 #{}", idx + 1),
                timestamp: format_unix_ts(ts),
                source: "本地快照".to_string(),
                summary,
                content,
            });
        }
    }

    // 2. Git log history if skill_dir resides inside a git repository
    let md_path = skill_dir.join("SKILL.md");
    if let Ok(out) = Command::new("git")
        .args([
            "-C",
            &skill_dir.to_string_lossy(),
            "rev-parse",
            "--show-toplevel",
        ])
        .output()
    {
        if out.status.success() {
            let repo_root = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            let real_md = fs::canonicalize(&md_path).unwrap_or(md_path);
            let real_root = fs::canonicalize(&repo_root).unwrap_or(repo_root);
            if let Ok(rel_md) = real_md.strip_prefix(&real_root) {
                let rel_str = rel_md.to_string_lossy().to_string();
                if let Ok(log_out) = Command::new("git")
                    .args([
                        "-C",
                        &real_root.to_string_lossy(),
                        "log",
                        "-n",
                        "12",
                        "--format=%h|%cs|%s",
                        "--",
                        &rel_str,
                    ])
                    .output()
                {
                    if log_out.status.success() {
                        for line in String::from_utf8_lossy(&log_out.stdout).lines() {
                            let parts: Vec<&str> = line.splitn(3, '|').collect();
                            if parts.len() < 3 {
                                continue;
                            }
                            let hash = parts[0];
                            let date = parts[1];
                            let msg = parts[2];
                            let content = Command::new("git")
                                .args([
                                    "-C",
                                    &real_root.to_string_lossy(),
                                    "show",
                                    &format!("{hash}:{rel_str}"),
                                ])
                                .output()
                                .ok()
                                .filter(|o| o.status.success())
                                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                                .unwrap_or_default();
                            if !content.is_empty() {
                                versions.push(SkillVersion {
                                    id: format!("git:{hash}"),
                                    label: hash.to_string(),
                                    timestamp: date.to_string(),
                                    source: "Git".to_string(),
                                    summary: msg.to_string(),
                                    content,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    versions
}

fn format_unix_ts(ts: u64) -> String {
    if ts == 0 {
        return "未知时间".to_string();
    }
    let out = Command::new("date")
        .args(["-r", &ts.to_string(), "+%m-%d %H:%M"])
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            return String::from_utf8_lossy(&o.stdout).trim().to_string();
        }
    }
    format!("{ts}")
}

/// Check if a skill is currently present (symlink or physical) in a global harness skills directory.
pub fn is_synced_to_target(skill_name: &str, target: &SyncTargetSpec) -> (bool, bool) {
    let primary = home_dir().join(target.rel_skills_dir).join(skill_name);
    if let Ok(m) = fs::symlink_metadata(&primary) {
        let is_sym = m.file_type().is_symlink()
            || fs::symlink_metadata(home_dir().join(target.rel_skills_dir))
                .map(|pm| pm.file_type().is_symlink())
                .unwrap_or(false);
        return (true, is_sym);
    }
    // Codex also uses nested ~/.codex/skills/skills/<name>
    if target.id == "codex" {
        let nested = home_dir().join(".codex/skills/skills").join(skill_name);
        if let Ok(m) = fs::symlink_metadata(&nested) {
            return (true, m.file_type().is_symlink());
        }
    }
    (false, false)
}

/// Toggle syncing a SkillFamily to a specific global harness directory.
pub fn toggle_harness_sync(
    family: &SkillFamily,
    target: &SyncTargetSpec,
) -> Result<String, String> {
    let home = home_dir();
    let target_parent = home.join(target.rel_skills_dir);
    let target_entry = target_parent.join(&family.name);
    let (present, is_sym) = is_synced_to_target(&family.name, target);

    if present {
        // Prevent removing the last physical canonical copy when toggling off ~/.agents
        if target.id == "agents-shared" && !is_sym && family.physical_count <= 1 {
            return Err("这是唯一实体源，不可直接取消；如需删除请使用移入废纸篓".to_string());
        }
        if is_sym {
            // Only remove the symlink entry itself (canonical copy untouched!)
            if fs::symlink_metadata(&target_entry)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                fs::remove_file(&target_entry)
                    .map_err(|e| format!("移除软链失败: {e}"))?;
                return Ok(format!("已取消 {} 的软链映射", target.name));
            }
            return Err("该目录通过父目录整体软链共享，请直接管理源目录".to_string());
        } else {
            move_to_trash(&target_entry)?;
            return Ok(format!("已将 {} 下的副本移入废纸篓", target.name));
        }
    }

    // Enabling sync: ensure canonical copy lives in ~/.agents/skills/<name>
    let agents_dir = home.join(".agents/skills");
    let canonical_dest = agents_dir.join(&family.name);
    if !canonical_dest.exists() {
        fs::create_dir_all(&agents_dir).map_err(|e| format!("创建 ~/.agents/skills 失败: {e}"))?;
        copy_dir_recursive(&family.canonical_dir, &canonical_dest)?;
    }

    if target.id == "agents-shared" {
        return Ok(format!(
            "已将 {} 收录至通用源 {}",
            family.name,
            shorten_home(&canonical_dest)
        ));
    }

    fs::create_dir_all(&target_parent)
        .map_err(|e| format!("创建 {} 目录失败: {e}", target.name))?;

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&canonical_dest, &target_entry)
            .map_err(|e| format!("建立软链失败: {e}"))?;
    }

    Ok(format!(
        "已通过子目录软链同步到 {}（指向 ~/.agents/skills/{}）",
        target.name, family.name
    ))
}

/// Compute a clean relative path from directory `from_dir` to `to_target` (e.g. `../../.agents/skills/foo`).
fn relative_path_between(from_dir: &Path, to_target: &Path) -> Option<PathBuf> {
    let from_comps: Vec<_> = from_dir.components().collect();
    let to_comps: Vec<_> = to_target.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return None;
    }
    let mut rel = PathBuf::new();
    for _ in common..from_comps.len() {
        rel.push("..");
    }
    for comp in &to_comps[common..] {
        rel.push(comp.as_os_str());
    }
    Some(rel)
}

/// Converge ONLY redundant GLOBAL Harness copies of a SkillFamily into `~/.agents/skills/<name>` + symlinks.
/// Project directories are NEVER touched or symlinked to global dirs.
pub fn converge_family_to_agents(family: &SkillFamily) -> Result<String, String> {
    let home = home_dir();
    let agents_root = home.join(".agents/skills");
    let canonical_dest = agents_root.join(&family.name);

    // Pick canonical source from Global instances only
    let global_canonical = family
        .instances
        .iter()
        .find(|i| i.scope == crate::model::ScopeKind::Global && !i.is_symlink)
        .or_else(|| {
            family
                .instances
                .iter()
                .find(|i| i.scope == crate::model::ScopeKind::Global)
        })
        .ok_or_else(|| "该 Skill 仅存在于项目目录，不做全局软链收敛".to_string())?;

    // 1. Snapshot canonical SKILL.md first
    if let Ok(raw) = fs::read_to_string(&global_canonical.skill_md_path) {
        let _ = create_snapshot(&family.name, &raw, "before-converge");
    }

    // 2. Ensure ~/.agents/skills/<name> holds the physical canonical copy
    if !canonical_dest.exists() {
        fs::create_dir_all(&agents_root).map_err(|e| format!("创建目录失败: {e}"))?;
        copy_dir_recursive(&global_canonical.real_dir, &canonical_dest)?;
    } else if fs::symlink_metadata(&canonical_dest)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        let real =
            fs::canonicalize(&canonical_dest).unwrap_or_else(|_| global_canonical.real_dir.clone());
        let _ = fs::remove_file(&canonical_dest);
        copy_dir_recursive(&real, &canonical_dest)?;
    }

    let real_canonical = fs::canonicalize(&canonical_dest).unwrap_or(canonical_dest.clone());
    let mut converted = 0usize;

    for inst in &family.instances {
        // Strictly GLOBAL harness copies only — never touch any project directory!
        if inst.scope != crate::model::ScopeKind::Global {
            continue;
        }
        if inst.is_symlink || inst.real_dir == real_canonical {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&inst.skill_md_path) {
            let _ = create_snapshot(&family.name, &raw, "before-converge");
        }
        move_to_trash(&inst.dir)?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&canonical_dest, &inst.dir)
                .map_err(|e| format!("重建软链失败: {e}"))?;
        }
        converted += 1;
    }

    Ok(format!(
        "已将 {} 处全局客户端副本收敛至 ~/.agents/skills/{}（项目目录不受影响，旧副本已移入废纸篓）",
        converted, family.name
    ))
}

/// Optionally deduplicate duplicate physical copies INSIDE THE SAME PROJECT by creating a
/// Git-safe relative symlink (e.g. `.claude/skills/foo -> ../../.agents/skills/foo`).
pub fn link_within_project_relative(
    skill_name: &str,
    canonical_dir: &Path,
    dup_dirs: &[PathBuf],
) -> Result<String, String> {
    let real_canon =
        fs::canonicalize(canonical_dir).unwrap_or_else(|_| canonical_dir.to_path_buf());
    let mut linked = 0usize;

    for dup in dup_dirs {
        let real_dup = fs::canonicalize(dup).unwrap_or_else(|_| dup.clone());
        if real_dup == real_canon {
            continue;
        }
        let Some(dup_parent) = dup.parent() else {
            continue;
        };
        let Some(rel_target) = relative_path_between(dup_parent, canonical_dir) else {
            return Err("无法计算项目内相对路径，已取消操作".to_string());
        };
        if let Ok(raw) = fs::read_to_string(dup.join("SKILL.md")) {
            let _ = create_snapshot(skill_name, &raw, "before-project-link");
        }
        let is_sym = fs::symlink_metadata(dup)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        if is_sym {
            fs::remove_file(dup).map_err(|e| format!("移除旧软链失败: {e}"))?;
        } else if dup.exists() {
            move_to_trash(dup)?;
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&rel_target, dup)
                .map_err(|e| format!("建立项目内相对软链失败: {e}"))?;
        }
        linked += 1;
    }

    if linked == 0 {
        return Ok("当前项目内已是单一副本，无需调整".to_string());
    }
    Ok(format!(
        "已将本项目内 {} 处重复目录转为仓内相对软链（Git 克隆可用，旧副本已进废纸篓）",
        linked
    ))
}

/// Convert an external symlink inside a project back into a real, Git-safe in-repo physical directory.
pub fn materialize_external_symlink(skill_name: &str, link_dir: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(link_dir).map_err(|e| format!("无法读取路径: {e}"))?;
    if !meta.file_type().is_symlink() {
        return Err("当前目录已经是实体目录，无需实体化".to_string());
    }
    let real_src = fs::canonicalize(link_dir).map_err(|_| "软链目标不存在或已失效".to_string())?;
    if !real_src.is_dir() {
        return Err("软链目标不是有效目录".to_string());
    }
    if let Ok(raw) = fs::read_to_string(real_src.join("SKILL.md")) {
        let _ = create_snapshot(skill_name, &raw, "before-materialize");
    }
    fs::remove_file(link_dir).map_err(|e| format!("移除软链失败: {e}"))?;
    copy_dir_recursive(&real_src, link_dir)?;
    Ok(format!(
        "已将 {} 恢复为仓库内实体目录（队友拉取即可完整获取）",
        shorten_home(link_dir)
    ))
}

/// Git-safe physical mirror sync from `src_dir` -> `dst_dir` (keeps real files in both repos).
pub fn mirror_sync_skill_dir(
    skill_name: &str,
    src_dir: &Path,
    dst_dir: &Path,
) -> Result<String, String> {
    let real_src = fs::canonicalize(src_dir).unwrap_or_else(|_| src_dir.to_path_buf());
    let real_dst = fs::canonicalize(dst_dir).unwrap_or_else(|_| dst_dir.to_path_buf());
    if real_src == real_dst {
        return Err("源目录与目标目录已是同一位置".to_string());
    }

    if let Ok(raw) = fs::read_to_string(dst_dir.join("SKILL.md")) {
        let _ = create_snapshot(skill_name, &raw, "before-mirror");
    }

    let is_sym = fs::symlink_metadata(dst_dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if is_sym {
        fs::remove_file(dst_dir).map_err(|e| format!("移除目标软链失败: {e}"))?;
    } else if dst_dir.exists() {
        move_to_trash(dst_dir)?;
    }

    copy_dir_recursive(&real_src, dst_dir)?;
    Ok(format!(
        "已将 {} 镜像同步至 {}（保留实体文件，Git 友好，旧版本已留存快照）",
        skill_name,
        shorten_home(dst_dir)
    ))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败: {e}"))?;
    let entries = fs::read_dir(src).map_err(|e| format!("读取源目录失败: {e}"))?;
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("复制文件失败: {e}"))?;
        }
    }
    Ok(())
}

/// Reveal path in macOS Finder.
pub fn reveal_in_finder(path: &Path) -> Result<(), String> {
    Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map_err(|e| format!("无法打开 Finder: {e}"))?;
    Ok(())
}

/// Open SKILL.md in external default text/code editor (after creating a backup snapshot).
pub fn open_in_external_editor(skill_name: &str, md_path: &Path) -> Result<(), String> {
    if let Ok(raw) = fs::read_to_string(md_path) {
        let _ = create_snapshot(skill_name, &raw, "before-external");
    }
    Command::new("open")
        .arg("-t")
        .arg(md_path)
        .spawn()
        .map_err(|e| format!("无法打开外部编辑器: {e}"))?;
    Ok(())
}

/// Sync a JSON-based MCP server entry to another detected JSON client config.
pub fn sync_mcp_to_client(
    server_name: &str,
    src_file: &Path,
    dest_file: &Path,
) -> Result<String, String> {
    let src_raw = fs::read_to_string(src_file).map_err(|e| format!("读取源配置失败: {e}"))?;
    let src_json: serde_json::Value =
        serde_json::from_str(&src_raw).map_err(|_| "源配置不是标准 JSON，暂不支持自动复制".to_string())?;

    let mut entry_val = None;
    for key in ["mcpServers", "mcp_servers", "servers", "context_servers"] {
        if let Some(v) = src_json.get(key).and_then(|m| m.get(server_name)) {
            entry_val = Some(v.clone());
            break;
        }
    }
    let Some(server_cfg) = entry_val else {
        return Err("未在源配置中找到对应 MCP 节点".to_string());
    };

    if let Some(parent) = dest_file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let mut dest_json: serde_json::Value = if dest_file.is_file() {
        let raw = fs::read_to_string(dest_file).map_err(|e| format!("读取目标配置失败: {e}"))?;
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };

    let root = dest_json
        .as_object_mut()
        .ok_or_else(|| "目标 JSON 根节点不是对象".to_string())?;
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or_else(|| "目标 mcpServers 字段格式异常".to_string())?;
    servers.insert(server_name.to_string(), server_cfg);

    let pretty = serde_json::to_string_pretty(&dest_json).map_err(|e| e.to_string())?;
    fs::write(dest_file, format!("{pretty}\n")).map_err(|e| format!("写入目标配置失败: {e}"))?;
    Ok(format!(
        "已将 {} 同步至 {}",
        server_name,
        shorten_home(dest_file)
    ))
}
