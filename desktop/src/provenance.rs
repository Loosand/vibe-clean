//! Skill provenance (origin tracking), smart upstream identification (`skills.sh`),
//! and real GitHub upstream update checking + one-click safe update.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::model::{SkillOrigin, SourceCandidate, UpdateCheckResult};
use crate::skills_ops::{content_fingerprint, create_snapshot, home_dir};

fn custom_sources_path() -> PathBuf {
    home_dir().join(".vibeclean/sources.json")
}

/// Load all known skill origins from:
/// 1. `~/.agents/.skill-lock.json` (global npx skills lockfile v3)
/// 2. `<project>/skills-lock.json` (project lockfiles v1)
/// 3. `~/.vibeclean/sources.json` (user-bound origins from Smart Discovery)
pub fn load_lockfile_origins(project_dirs: &[PathBuf]) -> HashMap<String, SkillOrigin> {
    let mut map: HashMap<String, SkillOrigin> = HashMap::new();

    // 1. Project lockfiles first (global or user-bound can enrich with skillPath)
    for pdir in project_dirs {
        let lock = pdir.join("skills-lock.json");
        parse_lockfile_into(&lock, "项目 lockfile", &mut map);
    }

    // 2. Global ~/.agents/.skill-lock.json
    let global_lock = home_dir().join(".agents/.skill-lock.json");
    parse_lockfile_into(&global_lock, "全局 lockfile", &mut map);

    // 3. User-bound ~/.vibeclean/sources.json (highest priority)
    let custom = custom_sources_path();
    parse_lockfile_into(&custom, "手动绑定", &mut map);

    map
}

fn parse_lockfile_into(path: &Path, via: &str, out: &mut HashMap<String, SkillOrigin>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(skills) = val.get("skills").and_then(|v| v.as_object()) else {
        return;
    };

    for (name, entry) in skills {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let source = obj
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if source.is_empty() {
            continue;
        }
        let source_type = obj
            .get("sourceType")
            .and_then(|v| v.as_str())
            .unwrap_or("github")
            .to_string();
        let source_url = obj
            .get("sourceUrl")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if source_type == "github" && source.contains('/') {
                    format!("https://github.com/{source}")
                } else if source.starts_with("http") {
                    source.clone()
                } else {
                    format!("https://{source}")
                }
            });
        let skill_path = obj
            .get("skillPath")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let updated_at = obj
            .get("updatedAt")
            .or_else(|| obj.get("installedAt"))
            .and_then(|v| v.as_str())
            .map(|s| s.chars().take(10).collect());

        out.insert(
            name.to_lowercase(),
            SkillOrigin {
                source,
                source_type,
                source_url: source_url.trim_end_matches(".git").to_string(),
                skill_path,
                updated_at,
                via: via.to_string(),
            },
        );
    }
}

/// Fallback: extract a GitHub `owner/repo` link mentioned inside SKILL.md itself.
pub fn extract_github_from_text(raw: &str) -> Option<SkillOrigin> {
    let needle = "https://github.com/";
    let idx = raw.find(needle)?;
    let rest = &raw[idx + needle.len()..];
    let parts: Vec<&str> = rest
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.' && c != '/')
        .next()
        .unwrap_or("")
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let owner = parts[0];
    let repo = parts[1].trim_end_matches(".git");
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    let source = format!("{owner}/{repo}");
    Some(SkillOrigin {
        source: source.clone(),
        source_type: "github".to_string(),
        source_url: format!("https://github.com/{source}"),
        skill_path: None,
        updated_at: None,
        via: "正文链接推断".to_string(),
    })
}

/// Persist a user-bound upstream source to `~/.vibeclean/sources.json`.
pub fn bind_custom_origin(
    skill_name: &str,
    source: &str,
    skill_path: Option<&str>,
) -> Result<(), String> {
    let path = custom_sources_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let mut root: serde_json::Value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({ "version": 1, "skills": {} }));

    let obj = root
        .as_object_mut()
        .ok_or_else(|| "sources.json 格式异常".to_string())?;
    let skills = obj
        .entry("skills")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or_else(|| "skills 字段异常".to_string())?;

    let mut entry = serde_json::json!({
        "source": source,
        "sourceType": "github",
        "sourceUrl": format!("https://github.com/{source}"),
    });
    if let Some(sp) = skill_path {
        entry["skillPath"] = serde_json::json!(sp);
    }
    skills.insert(skill_name.to_string(), entry);

    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{pretty}\n")).map_err(|e| format!("写入绑定失败: {e}"))
}

fn curl_get(url: &str) -> Result<String, String> {
    let out = Command::new("curl")
        .args([
            "-sSL",
            "--fail",
            "--max-time",
            "8",
            "-H",
            "User-Agent: vibeclean-desktop",
            url,
        ])
        .output()
        .map_err(|e| format!("网络请求失败: {e}"))?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        return Err(format!("请求失败 (HTTP/curl {code})"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Smartly discover candidate GitHub origins for an unlinked skill via `skills.sh` registry API.
pub fn search_smart_origins(skill_name: &str) -> Result<Vec<SourceCandidate>, String> {
    let q: String = skill_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '+' })
        .collect();
    let url = format!("https://skills.sh/api/search?q={q}");
    let body = curl_get(&url)?;
    let val: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析搜索结果失败: {e}"))?;

    let mut results = Vec::new();
    if let Some(arr) = val.get("skills").and_then(|v| v.as_array()) {
        for item in arr.iter().take(6) {
            let Some(source) = item.get("source").and_then(|v| v.as_str()) else {
                continue;
            };
            let name = item
                .get("name")
                .or_else(|| item.get("skillId"))
                .and_then(|v| v.as_str())
                .unwrap_or(skill_name);
            let installs = item.get("installs").and_then(|v| v.as_u64()).unwrap_or(0);
            results.push(SourceCandidate {
                source: source.to_string(),
                skill_name: name.to_string(),
                installs,
                url: format!("https://github.com/{source}"),
            });
        }
    }
    Ok(results)
}

/// Check GitHub upstream for updates by comparing latest commit & raw `SKILL.md` content fingerprint.
pub fn check_github_update(
    skill_name: &str,
    origin: &SkillOrigin,
    local_md_path: &Path,
) -> Result<UpdateCheckResult, String> {
    if origin.source_type != "github" || !origin.source.contains('/') {
        return Err("仅 GitHub 仓库来源支持自动检查更新".to_string());
    }
    let repo = origin.source.trim_end_matches(".git");
    let local_raw = fs::read_to_string(local_md_path).unwrap_or_default();
    let local_hash = content_fingerprint(&local_raw);

    // Try explicit skillPath first, then common standard locations in GitHub skill repos
    let mut candidate_paths: Vec<String> = Vec::new();
    if let Some(sp) = &origin.skill_path {
        candidate_paths.push(sp.clone());
    }
    for fallback in [
        format!("skills/{skill_name}/SKILL.md"),
        format!(".agents/skills/{skill_name}/SKILL.md"),
        format!("{skill_name}/SKILL.md"),
        "SKILL.md".to_string(),
    ] {
        if !candidate_paths.contains(&fallback) {
            candidate_paths.push(fallback);
        }
    }

    let mut found_path = None;
    let mut remote_raw = None;
    for path in &candidate_paths {
        let raw_url = format!("https://raw.githubusercontent.com/{repo}/HEAD/{path}");
        if let Ok(text) = curl_get(&raw_url) {
            if !text.trim().is_empty() {
                found_path = Some(path.clone());
                remote_raw = Some(text);
                break;
            }
        }
    }

    let (resolved_path, remote_text) = match (found_path, remote_raw) {
        (Some(p), Some(t)) => (p, t),
        _ => {
            return Err(format!(
                "未能从 github.com/{repo} 定位 {skill_name}/SKILL.md（可能为私有仓库或目录结构已变更）"
            ));
        }
    };

    let remote_hash = content_fingerprint(&remote_text);
    let has_update = remote_hash != local_hash;

    // Also fetch latest commit metadata for this file (best-effort)
    let mut commit_sha = String::new();
    let mut commit_date = String::new();
    let mut commit_msg = String::new();
    let api_url = format!(
        "https://api.github.com/repos/{repo}/commits?path={resolved_path}&per_page=1"
    );
    if let Ok(api_body) = curl_get(&api_url) {
        if let Ok(arr) = serde_json::from_str::<serde_json::Value>(&api_body) {
            if let Some(first) = arr.as_array().and_then(|a| a.first()) {
                commit_sha = first
                    .get("sha")
                    .and_then(|v| v.as_str())
                    .map(|s| s.chars().take(7).collect())
                    .unwrap_or_default();
                commit_date = first
                    .pointer("/commit/committer/date")
                    .or_else(|| first.pointer("/commit/author/date"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.chars().take(10).collect())
                    .unwrap_or_default();
                commit_msg = first
                    .pointer("/commit/message")
                    .and_then(|v| v.as_str())
                    .and_then(|m| m.lines().next())
                    .unwrap_or("")
                    .to_string();
            }
        }
    }

    Ok(UpdateCheckResult {
        skill_name: skill_name.to_string(),
        repo: repo.to_string(),
        resolved_path,
        has_update,
        commit_sha,
        commit_date,
        commit_msg,
        remote_content: remote_text,
    })
}

/// Apply an upstream SKILL.md update safely (auto-snapshots current local file first).
pub fn apply_upstream_update(
    skill_name: &str,
    local_md_path: &Path,
    remote_content: &str,
) -> Result<(), String> {
    if let Ok(old) = fs::read_to_string(local_md_path) {
        let _ = create_snapshot(skill_name, &old, "before-update");
    }
    fs::write(local_md_path, remote_content).map_err(|e| format!("写入更新失败: {e}"))
}

/// Compute a concise line-by-line unified diff summary between two text versions (max 60 diff lines).
pub fn compute_simple_diff(base_text: &str, other_text: &str) -> Vec<(char, String)> {
    let a: Vec<&str> = base_text.lines().collect();
    let b: Vec<&str> = other_text.lines().collect();
    let mut out = Vec::new();
    let max_len = a.len().max(b.len());
    let mut ai = 0usize;
    let mut bi = 0usize;

    while ai < a.len() || bi < b.len() {
        if out.len() >= 60 {
            out.push((' ', "…（差异行过多，仅展示前 60 处变化）".to_string()));
            break;
        }
        match (a.get(ai), b.get(bi)) {
            (Some(la), Some(lb)) if la == lb => {
                ai += 1;
                bi += 1;
            }
            (Some(la), Some(lb)) => {
                // Look ahead slightly to resync insertions/deletions
                if b.get(bi + 1.. (bi + 5).min(b.len()))
                    .is_some_and(|sl| sl.contains(la))
                {
                    out.push(('+', (*lb).to_string()));
                    bi += 1;
                } else if a.get(ai + 1..(ai + 5).min(a.len()))
                    .is_some_and(|sl| sl.contains(lb))
                {
                    out.push(('-', (*la).to_string()));
                    ai += 1;
                } else {
                    out.push(('-', (*la).to_string()));
                    out.push(('+', (*lb).to_string()));
                    ai += 1;
                    bi += 1;
                }
            }
            (Some(la), None) => {
                out.push(('-', (*la).to_string()));
                ai += 1;
            }
            (None, Some(lb)) => {
                out.push(('+', (*lb).to_string()));
                bi += 1;
            }
            (None, None) => break,
        }
        if ai > max_len + 10 || bi > max_len + 10 {
            break;
        }
    }
    out
}

pub fn open_url(url: &str) -> Result<(), String> {
    Command::new("open")
        .arg(url)
        .spawn()
        .map_err(|e| format!("无法打开链接: {e}"))?;
    Ok(())
}
