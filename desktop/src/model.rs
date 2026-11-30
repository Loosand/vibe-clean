#![allow(dead_code)]

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    Ai,
    Dev,
}

#[derive(Debug, Clone)]
pub struct CacheTarget {
    pub path: PathBuf,
    pub bytes: u64,
    pub children_only: bool,
    pub preserve_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CacheGroup {
    pub id: String,
    pub kind: CacheKind,
    pub icon_id: String,
    pub title: String,
    pub summary: String,
    pub total_bytes: u64,
    pub size_pending: bool,
    pub targets: Vec<CacheTarget>,
    pub cleaned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    Global,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerKind {
    Harness,
    Project,
}

#[derive(Debug, Clone)]
pub struct SkillContainer {
    pub id: String,
    pub kind: ContainerKind,
    pub icon_id: String,
    pub title: String,
    pub subtitle: String,
    pub root_path: PathBuf,
    pub subdirs_note: String,
    pub total_l1_tokens: usize,
    pub issue_count: usize,
    pub skills: Vec<SkillItem>,
}

#[derive(Debug, Clone)]
pub struct SkillLinkRef {
    pub label: String,
    pub path: PathBuf,
    pub via_parent_dir: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SkillMetadata {
    pub fm_name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub has_frontmatter: bool,
    pub l1_tokens: usize,
    pub line_count: usize,
    pub content_hash: String,
    pub body_preview: String,
    pub extra_files: Vec<String>,
    pub embedded_origin: Option<SkillOrigin>,
}

#[derive(Debug, Clone)]
pub struct SkillItem {
    pub id: String,
    pub name: String,
    pub icon_id: String,
    pub harness_id: String,
    pub source_label: String,
    pub display_source: String,
    pub dir: PathBuf,
    pub real_dir: PathBuf,
    pub skill_md_path: PathBuf,
    pub is_symlink: bool,
    pub size_bytes: u64,
    pub scope: ScopeKind,
    pub project_name: Option<String>,
    pub in_git_repo: bool,
    pub external_git_symlink: bool,
    pub linked_by: Vec<SkillLinkRef>,
    pub duplicate_of: Option<PathBuf>,
    pub meta: SkillMetadata,
    pub cleaned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriftStatus {
    /// Clean single source (or cleanly isolated per-project physical copies).
    Unified,
    /// Global Harness drift: 2+ global harnesses hold identical physical copies — converge to ~/.agents.
    Duplicate,
    /// Global Harness drift: 2+ global harnesses hold DIFFERENT physical copies — review & converge.
    Diverged,
    /// Gentle, non-forced hint: within the SAME project, 2+ subdirs (e.g. .agents & .claude) hold
    /// separate physical copies that can optionally be linked via an in-repo relative symlink.
    ProjectLocalDup { same_content: bool },
    /// Informational: exists in 2+ projects (or project + global), kept cleanly independent as real files.
    ProjectMulti { same_content: bool },
    /// Missing YAML frontmatter name or description.
    Incomplete,
}

impl DriftStatus {
    /// Only true global harness drift triggers active drift alerts.
    pub fn is_true_drift(self) -> bool {
        matches!(self, DriftStatus::Duplicate | DriftStatus::Diverged)
    }
}

#[derive(Debug, Clone)]
pub struct SkillOrigin {
    pub source: String,
    pub source_type: String,
    pub source_url: String,
    pub skill_path: Option<String>,
    pub updated_at: Option<String>,
    pub via: String,
}

#[derive(Debug, Clone)]
pub struct SourceCandidate {
    pub source: String,
    pub skill_name: String,
    pub installs: u64,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub skill_name: String,
    pub repo: String,
    pub resolved_path: String,
    pub has_update: bool,
    pub commit_sha: String,
    pub commit_date: String,
    pub commit_msg: String,
    pub remote_content: String,
}

/// Aggregated view of a skill across all harnesses & projects on the machine.
#[derive(Debug, Clone)]
pub struct SkillFamily {
    pub name: String,
    pub icon_id: String,
    pub description: String,
    pub l1_tokens: usize,
    pub total_bytes: u64,
    pub canonical_dir: PathBuf,
    pub canonical_md: PathBuf,
    pub status: DriftStatus,
    pub physical_count: usize,
    pub symlink_count: usize,
    pub instances: Vec<SkillItem>,
    pub harness_labels: Vec<String>,
    pub project_labels: Vec<String>,
    pub origin: Option<SkillOrigin>,
}

#[derive(Debug, Clone)]
pub struct McpItem {
    pub id: String,
    pub server_name: String,
    pub icon_id: String,
    pub harness_id: String,
    pub harness_name: String,
    pub config_file: PathBuf,
    pub disabled: bool,
    pub transport: String,
    pub command_or_url: String,
    pub scope: ScopeKind,
    pub project_name: Option<String>,
    pub cleaned: bool,
}

#[derive(Debug, Clone)]
pub struct McpFamily {
    pub server_name: String,
    pub transport: String,
    pub command_or_url: String,
    pub has_drift: bool,
    pub drift_note: Option<String>,
    pub instances: Vec<McpItem>,
}

#[derive(Debug, Clone)]
pub struct ClientPath {
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct ClientItem {
    pub id: String,
    pub icon_id: String,
    pub name: String,
    pub description: String,
    pub paths: Vec<ClientPath>,
    pub total_bytes: u64,
    pub size_pending: bool,
    pub auto_discovered: bool,
    pub uninstalled_reason: Option<String>,
    pub cleaned: bool,
}

#[derive(Debug, Clone)]
pub struct SkillVersion {
    pub id: String,
    pub label: String,
    pub timestamp: String,
    pub source: String, // "本地快照" | "Git"
    pub summary: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub sizes_ready: bool,
    pub fast_ms: u64,
    pub scanned_project_roots: Vec<String>,
    pub ai_caches: Vec<CacheGroup>,
    pub dev_caches: Vec<CacheGroup>,
    pub skills: Vec<SkillItem>,
    pub project_skills: Vec<SkillItem>,
    pub skill_containers: Vec<SkillContainer>,
    pub skill_families: Vec<SkillFamily>,
    pub mcps: Vec<McpItem>,
    pub project_mcps: Vec<McpItem>,
    pub mcp_families: Vec<McpFamily>,
    pub clients: Vec<ClientItem>,
    pub total_ai_cache_bytes: u64,
    pub total_dev_cache_bytes: u64,
    pub total_client_bytes: u64,
    pub global_l1_tokens: usize,
    pub drift_issue_count: usize,
    pub project_multi_count: usize,
    pub external_git_link_count: usize,
}

impl ScanReport {
    pub fn recompute_totals(&mut self) {
        self.total_ai_cache_bytes = self
            .ai_caches
            .iter()
            .filter(|g| !g.cleaned)
            .map(|g| g.total_bytes)
            .sum();
        self.total_dev_cache_bytes = self
            .dev_caches
            .iter()
            .filter(|g| !g.cleaned)
            .map(|g| g.total_bytes)
            .sum();
        self.total_client_bytes = self
            .clients
            .iter()
            .filter(|c| !c.cleaned)
            .map(|c| c.total_bytes)
            .sum();
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 || v >= 100.0 {
        format!("{v:.0} {}", UNITS[i])
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

pub fn shorten_home(p: &std::path::Path) -> String {
    if let Ok(home) = std::env::var("HOME") {
        let s = p.to_string_lossy();
        if s == home {
            return "~".to_string();
        }
        if let Some(rest) = s.strip_prefix(&format!("{home}/")) {
            return format!("~/{rest}");
        }
    }
    p.to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(15 * 1024 * 1024), "15.0 MB");
        assert_eq!(format_bytes(250 * 1024 * 1024), "250 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn drift_status_true_drift_flags_only_global_drift() {
        assert!(!DriftStatus::Unified.is_true_drift());
        assert!(DriftStatus::Duplicate.is_true_drift());
        assert!(DriftStatus::Diverged.is_true_drift());
        assert!(!DriftStatus::ProjectLocalDup { same_content: true }.is_true_drift());
        assert!(!DriftStatus::ProjectMulti { same_content: false }.is_true_drift());
        assert!(!DriftStatus::Incomplete.is_true_drift());
    }
}
