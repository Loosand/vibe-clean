use std::collections::HashSet;
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use winc_render::{Color, FontKind, Frame, Rect, Stroke, rounded_outline};

use crate::editor::SkillEditor;
use crate::icons::IconAtlas;
use crate::model::{
    ContainerKind, DriftStatus, ScanReport, ScopeKind, SkillContainer, SkillFamily, SkillItem,
    SkillVersion, SourceCandidate, UpdateCheckResult, format_bytes, shorten_home,
};
use crate::rich_markdown::{
    MdLineState, RichHit, RichMarkdownCache, advance_md_state, draw_highlighted_md_line,
    initial_md_state,
};
use crate::skills_ops::{SYNC_TARGETS, is_synced_to_target};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Skills,
    Mcp,
    Guide,
    Maintenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Read,
    Sync,
    Versions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaintenanceTab {
    AiCache,
    DevCache,
    Clients,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    MaintenanceClean,
    RemoveMcp(String),
    ConvergeSkill(String),
    ConvergeAllDuplicates,
}

#[derive(Debug, Clone)]
pub struct ConfirmDialog {
    pub title: String,
    pub subtitle: String,
    pub items: Vec<String>,
    pub footer_note: String,
    pub confirm_label: String,
    pub is_danger: bool,
    pub action: PendingAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    TitlebarDrag,
    Nav(Page),
    OpenContainer(String),
    BackToContainers,
    FocusSearch,
    ClearSearch,
    SelectSkill(String),
    SelectContainerSkill { name: String, dir: PathBuf },
    DetailTab(DetailTab),
    StartEditSkill,
    SaveEditSkill,
    CancelEditSkill,
    EditorClick { row: usize, col: usize },
    OpenExternalSkill,
    RevealPath(PathBuf),
    OpenUrl(String),
    CopyCode(String),
    CheckUpdate(String),
    ApplyUpdate(String),
    SmartDiscoverOrigin(String),
    BindOrigin { skill_name: String, source: String },
    CompareDiverged { label: String, path: PathBuf },
    CloseDiff,
    ToggleHarnessSync { skill_name: String, target_id: String },
    ConvergeSkill(String),
    LinkWithinProject {
        skill_name: String,
        canonical_dir: PathBuf,
        dup_dirs: Vec<PathBuf>,
    },
    MirrorSyncSkill {
        skill_name: String,
        src_dir: PathBuf,
        dst_dir: PathBuf,
    },
    MaterializeSkill {
        skill_name: String,
        link_dir: PathBuf,
    },
    ConvergeAllDuplicates,
    CreateSnapshot(String),
    SelectVersion(String),
    RestoreVersion { skill_name: String, version_id: String },
    SelectMcp(String),
    RemoveMcp(String),
    SyncMcp { server_name: String, src: PathBuf, dest: PathBuf },
    JumpToSkillSync(String),
    MaintenanceTab(MaintenanceTab),
    ToggleMaintItem(String),
    ToggleMaintSelectAll,
    RequestClean,
    ConfirmDialog,
    CancelDialog,
    DialogNoop,
    Rescan,
    ToggleTheme,
    DismissToast,
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
    pub clickable: bool,
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
}

pub struct AppState {
    pub report: Option<Arc<ScanReport>>,
    pub scanning: bool,
    pub busy: bool,
    pub dark: bool,

    pub page: Page,

    // Skills Studio state
    pub selected_container_id: Option<String>,
    pub selected_skill_dir: Option<PathBuf>,
    pub search_query: String,
    pub search_focused: bool,
    pub filtered_skill_indices: Vec<usize>,
    pub filtered_container_skill_indices: Vec<usize>,
    pub selected_skill_name: Option<String>,
    pub detail_tab: DetailTab,
    pub cached_skill_md_path: Option<PathBuf>,
    pub cached_skill_md_text: Arc<str>,
    pub cached_desc_key: (String, i32),
    pub cached_desc_lines: Vec<String>,
    pub cached_sync_states: Option<(String, Vec<(bool, bool)>)>,
    pub rich_md: RichMarkdownCache,
    pub cached_versions_for: Option<String>,
    pub versions_loading: bool,
    pub cached_versions: Vec<SkillVersion>,
    pub selected_version_id: Option<String>,
    pub editor: SkillEditor,
    pub editor_line_states: Vec<MdLineState>,
    pub editor_states_dirty: bool,

    // Provenance / Update / Diff state
    pub update_checking_for: Option<String>,
    pub update_result: Option<UpdateCheckResult>,
    pub discover_busy_for: Option<String>,
    pub discover_for: Option<String>,
    pub discover_candidates: Vec<SourceCandidate>,
    pub diff_target_label: Option<String>,
    pub diff_lines: Vec<(char, String)>,

    // MCP Hub state
    pub selected_mcp_name: Option<String>,

    // Secondary Maintenance state
    pub maint_tab: MaintenanceTab,
    pub selected_ai_caches: HashSet<String>,
    pub selected_dev_caches: HashSet<String>,
    pub selected_clients: HashSet<String>,
    pub confirm_dialog: Option<ConfirmDialog>,

    // Independent scroll positions for smooth multi-pane browsing
    pub master_scroll_y: f32,
    pub master_max_scroll: f32,
    pub detail_scroll_y: f32,
    pub detail_max_scroll: f32,
    pub page_scroll_y: f32,
    pub page_max_scroll: f32,

    // Last rendered scroll viewports for wheel routing
    pub master_viewport: Rect,
    pub detail_viewport: Rect,
    pub page_viewport: Rect,

    pub cursor: (f32, f32),
    pub toast: Option<ToastMessage>,
}

impl AppState {
    pub fn new(dark: bool) -> Self {
        Self {
            report: None,
            scanning: true,
            busy: false,
            dark,
            page: Page::Skills,
            selected_container_id: None,
            selected_skill_dir: None,
            search_query: String::new(),
            search_focused: false,
            filtered_skill_indices: Vec::new(),
            filtered_container_skill_indices: Vec::new(),
            selected_skill_name: None,
            detail_tab: DetailTab::Read,
            cached_skill_md_path: None,
            cached_skill_md_text: Arc::from(""),
            cached_desc_key: (String::new(), 0),
            cached_desc_lines: Vec::new(),
            cached_sync_states: None,
            rich_md: RichMarkdownCache::default(),
            cached_versions_for: None,
            versions_loading: false,
            cached_versions: Vec::new(),
            selected_version_id: None,
            editor: SkillEditor::default(),
            editor_line_states: Vec::new(),
            editor_states_dirty: true,
            update_checking_for: None,
            update_result: None,
            discover_busy_for: None,
            discover_for: None,
            discover_candidates: Vec::new(),
            diff_target_label: None,
            diff_lines: Vec::new(),
            selected_mcp_name: None,
            maint_tab: MaintenanceTab::AiCache,
            selected_ai_caches: HashSet::new(),
            selected_dev_caches: HashSet::new(),
            selected_clients: HashSet::new(),
            confirm_dialog: None,
            master_scroll_y: 0.0,
            master_max_scroll: 0.0,
            detail_scroll_y: 0.0,
            detail_max_scroll: 0.0,
            page_scroll_y: 0.0,
            page_max_scroll: 0.0,
            master_viewport: Rect::default(),
            detail_viewport: Rect::default(),
            page_viewport: Rect::default(),
            cursor: (-1000.0, -1000.0),
            toast: None,
        }
    }

    pub fn apply_fresh_report(&mut self, report: ScanReport) {
        self.selected_ai_caches = report
            .ai_caches
            .iter()
            .filter(|g| !g.cleaned)
            .map(|g| g.id.clone())
            .collect();
        self.selected_dev_caches.clear();
        self.selected_clients.clear();
        self.confirm_dialog = None;

        // Preserve selected container if it still exists
        if let Some(cid) = &self.selected_container_id {
            if !report.skill_containers.iter().any(|c| &c.id == cid) {
                self.selected_container_id = None;
                self.selected_skill_dir = None;
            }
        }

        // Preserve current skill selection if it still exists, otherwise pick first in container or family
        if let Some(cid) = &self.selected_container_id {
            if let Some(c) = report.skill_containers.iter().find(|c| &c.id == cid) {
                let keep = self.selected_skill_dir.as_ref().and_then(|dir| {
                    c.skills.iter().find(|s| &s.dir == dir).map(|s| (s.name.clone(), s.dir.clone()))
                }).or_else(|| {
                    self.selected_skill_name.as_ref().and_then(|name| {
                        c.skills.iter().find(|s| &s.name == name).map(|s| (s.name.clone(), s.dir.clone()))
                    })
                });
                if let Some((n, d)) = keep {
                    self.selected_skill_name = Some(n);
                    self.selected_skill_dir = Some(d);
                } else if let Some(first) = c.skills.first() {
                    self.selected_skill_name = Some(first.name.clone());
                    self.selected_skill_dir = Some(first.dir.clone());
                } else {
                    self.selected_skill_name = None;
                    self.selected_skill_dir = None;
                }
            }
        } else {
            let keep_skill = self.selected_skill_name.as_ref().and_then(|name| {
                report
                    .skill_families
                    .iter()
                    .find(|f| &f.name == name)
                    .map(|f| f.name.clone())
            });
            self.selected_skill_name = keep_skill
                .or_else(|| report.skill_families.first().map(|f| f.name.clone()));
            self.selected_skill_dir = None;
        }

        let keep_mcp = self.selected_mcp_name.as_ref().and_then(|name| {
            report
                .mcp_families
                .iter()
                .find(|m| &m.server_name == name)
                .map(|m| m.server_name.clone())
        });
        self.selected_mcp_name = keep_mcp
            .or_else(|| report.mcp_families.first().map(|m| m.server_name.clone()));

        self.cached_skill_md_path = None;
        self.cached_desc_key = (String::new(), 0);
        self.cached_sync_states = None;
        self.rich_md.invalidate();
        self.cached_versions_for = None;
        self.versions_loading = false;
        self.scanning = false;
        self.report = Some(Arc::new(report));
        self.rebuild_filtered_skills();
        self.refresh_selected_skill_content();
    }

    pub fn selected_container(&self) -> Option<&SkillContainer> {
        let r = self.report.as_ref()?;
        let cid = self.selected_container_id.as_deref()?;
        r.skill_containers.iter().find(|c| c.id == cid)
    }

    pub fn open_container(&mut self, container_id: String) {
        self.editor.close();
        self.selected_container_id = Some(container_id);
        self.search_query.clear();
        self.search_focused = false;
        self.master_scroll_y = 0.0;
        self.detail_scroll_y = 0.0;
        self.diff_target_label = None;
        self.diff_lines.clear();
        self.cached_versions_for = None;
        self.cached_sync_states = None;
        self.rebuild_filtered_skills();
        if let Some((name, dir)) = self.selected_container().and_then(|c| {
            self.filtered_container_skill_indices
                .first()
                .and_then(|&idx| c.skills.get(idx))
                .or_else(|| c.skills.first())
                .map(|s| (s.name.clone(), s.dir.clone()))
        }) {
            self.selected_skill_name = Some(name);
            self.selected_skill_dir = Some(dir);
        } else {
            self.selected_skill_name = None;
            self.selected_skill_dir = None;
        }
        self.refresh_selected_skill_content();
    }

    pub fn rebuild_filtered_skills(&mut self) {
        self.filtered_skill_indices.clear();
        self.filtered_container_skill_indices.clear();
        let Some(r) = &self.report else {
            return;
        };
        let q = self.search_query.trim().to_lowercase();

        if let Some(cid) = self.selected_container_id.as_deref() {
            if let Some(container) = r.skill_containers.iter().find(|c| c.id == cid) {
                for (idx, s) in container.skills.iter().enumerate() {
                    if !q.is_empty() {
                        let desc = s.meta.description.as_deref().unwrap_or("");
                        let matched = s.name.to_lowercase().contains(&q)
                            || desc.to_lowercase().contains(&q)
                            || s.display_source.to_lowercase().contains(&q);
                        if !matched {
                            continue;
                        }
                    }
                    self.filtered_container_skill_indices.push(idx);
                }
            }
        }

        for (idx, f) in r.skill_families.iter().enumerate() {
            if !q.is_empty() {
                let matched = f.name.to_lowercase().contains(&q)
                    || f.description.to_lowercase().contains(&q)
                    || f.harness_labels.iter().any(|h| h.to_lowercase().contains(&q))
                    || f.project_labels.iter().any(|p| p.to_lowercase().contains(&q))
                    || f.origin
                        .as_ref()
                        .is_some_and(|o| o.source.to_lowercase().contains(&q));
                if !matched {
                    continue;
                }
            }
            self.filtered_skill_indices.push(idx);
        }

        // Auto-sync detail selection when global search filters out the current skill
        if self.selected_container_id.is_none() && !q.is_empty() {
            let keep = self
                .selected_skill_name
                .as_deref()
                .is_some_and(|cur| {
                    self.filtered_skill_indices
                        .iter()
                        .any(|&idx| r.skill_families.get(idx).is_some_and(|f| f.name == cur))
                });
            if !keep {
                self.selected_skill_name = self
                    .filtered_skill_indices
                    .first()
                    .and_then(|&idx| r.skill_families.get(idx))
                    .map(|f| f.name.clone());
                self.selected_skill_dir = None;
            }
        }
    }

    pub fn first_filtered_skill_name(&self) -> Option<String> {
        let r = self.report.as_ref()?;
        if let Some(c) = self.selected_container() {
            let &idx = self.filtered_container_skill_indices.first()?;
            return c.skills.get(idx).map(|s| s.name.clone());
        }
        let &idx = self.filtered_skill_indices.first()?;
        r.skill_families.get(idx).map(|f| f.name.clone())
    }

    pub fn selected_skill_family(&self) -> Option<&SkillFamily> {
        let r = self.report.as_ref()?;
        let name = self.selected_skill_name.as_deref()?;
        r.skill_families
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// Exact active SkillItem (container instance when inside a folder, or family canonical copy in global search).
    pub fn active_skill_item(&self) -> Option<SkillItem> {
        if let Some(c) = self.selected_container() {
            if let Some(dir) = &self.selected_skill_dir {
                if let Some(s) = c.skills.iter().find(|s| &s.dir == dir) {
                    return Some(s.clone());
                }
            }
            if let Some(name) = self.selected_skill_name.as_deref() {
                if let Some(s) = c.skills.iter().find(|s| s.name.eq_ignore_ascii_case(name)) {
                    return Some(s.clone());
                }
            }
        }
        self.selected_skill_family()
            .and_then(|f| f.instances.first().cloned())
    }

    pub fn active_skill_md_path(&self) -> Option<PathBuf> {
        self.active_skill_item()
            .map(|s| s.skill_md_path)
            .or_else(|| self.selected_skill_family().map(|f| f.canonical_md.clone()))
    }

    pub fn active_skill_dir(&self) -> Option<PathBuf> {
        self.active_skill_item()
            .map(|s| s.real_dir)
            .or_else(|| self.selected_skill_family().map(|f| f.canonical_dir.clone()))
    }

    pub fn refresh_selected_skill_content(&mut self) {
        let Some(md_path) = self.active_skill_md_path() else {
            self.cached_skill_md_path = None;
            self.cached_skill_md_text = Arc::from("");
            return;
        };
        if self.cached_skill_md_path.as_ref() != Some(&md_path) {
            let text =
                fs::read_to_string(&md_path).unwrap_or_else(|_| "(无法读取 SKILL.md)".to_string());
            self.cached_skill_md_text = Arc::from(text);
            self.cached_skill_md_path = Some(md_path);
            self.cached_desc_key = (String::new(), 0);
            self.detail_scroll_y = 0.0;
        }
    }

    pub fn ensure_sync_states_cached(&mut self, skill_name: &str) {
        if self
            .cached_sync_states
            .as_ref()
            .is_some_and(|(n, _)| n == skill_name)
        {
            return;
        }
        let states: Vec<(bool, bool)> = SYNC_TARGETS
            .iter()
            .map(|t| is_synced_to_target(skill_name, t))
            .collect();
        self.cached_sync_states = Some((skill_name.to_string(), states));
    }

    pub fn ensure_editor_line_states(&mut self) {
        if !self.editor_states_dirty && self.editor_line_states.len() == self.editor.lines.len() {
            return;
        }
        self.editor_line_states.clear();
        self.editor_line_states.reserve(self.editor.lines.len());
        let mut st = initial_md_state();
        for line in &self.editor.lines {
            self.editor_line_states.push(st);
            st = advance_md_state(line, st);
        }
        self.editor_states_dirty = false;
    }

    pub fn maintenance_selection_summary(&self) -> (usize, usize, u64) {
        let Some(report) = &self.report else {
            return (0, 0, 0);
        };
        match self.maint_tab {
            MaintenanceTab::AiCache => {
                let visible: Vec<_> = report.ai_caches.iter().filter(|g| !g.cleaned).collect();
                let sel: Vec<_> = visible
                    .iter()
                    .filter(|g| self.selected_ai_caches.contains(&g.id))
                    .collect();
                (sel.len(), visible.len(), sel.iter().map(|g| g.total_bytes).sum())
            }
            MaintenanceTab::DevCache => {
                let visible: Vec<_> = report.dev_caches.iter().filter(|g| !g.cleaned).collect();
                let sel: Vec<_> = visible
                    .iter()
                    .filter(|g| self.selected_dev_caches.contains(&g.id))
                    .collect();
                (sel.len(), visible.len(), sel.iter().map(|g| g.total_bytes).sum())
            }
            MaintenanceTab::Clients => {
                let visible: Vec<_> = report.clients.iter().filter(|c| !c.cleaned).collect();
                let sel: Vec<_> = visible
                    .iter()
                    .filter(|c| self.selected_clients.contains(&c.id))
                    .collect();
                (sel.len(), visible.len(), sel.iter().map(|c| c.total_bytes).sum())
            }
        }
    }
}

/// Winc-inspired restrained native macOS palette (晴昼 / 夜航).
#[derive(Clone, Copy)]
pub struct Theme {
    pub sidebar: Color,
    pub canvas: Color,
    pub group: Color,
    pub group_edge: Color,
    pub recessed: Color,
    pub separator: Color,
    pub hover: Color,
    pub nav_active: Color,
    pub seg_track: Color,
    pub seg_active: Color,
    pub seg_edge: Color,
    pub switch_off: Color,
    pub switch_knob: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub accent_fill: Color,
    pub danger: Color,
    pub danger_fill: Color,
    pub sage: Color,
    pub warning: Color,
    pub scrollbar: Color,
    pub toast_bg: Color,
    pub toast_fg: Color,
}

impl Theme {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                sidebar: Color::hex(0x15171C),
                canvas: Color::hex(0x1B1E24),
                group: Color::hex(0x21252D),
                group_edge: Color::hex(0xFFFFFF).alpha(0.06),
                recessed: Color::hex(0x181B21),
                separator: Color::hex(0xFFFFFF).alpha(0.055),
                hover: Color::hex(0xFFFFFF).alpha(0.045),
                nav_active: Color::hex(0xFFFFFF).alpha(0.08),
                seg_track: Color::hex(0x14161B),
                seg_active: Color::hex(0x292E38),
                seg_edge: Color::hex(0xFFFFFF).alpha(0.08),
                switch_off: Color::hex(0xFFFFFF).alpha(0.14),
                switch_knob: Color::hex(0xF1F3F7),
                text: Color::hex(0xD8DCE3),
                text_muted: Color::hex(0x959CA8),
                text_dim: Color::hex(0x656C78),
                accent: Color::hex(0x78AEF2),
                accent_fill: Color::hex(0x3D6FC4),
                danger: Color::hex(0xEB7F6C),
                danger_fill: Color::hex(0xC9423B),
                sage: Color::hex(0x5FBFA0),
                warning: Color::hex(0xE2BA6A),
                scrollbar: Color::hex(0xFFFFFF).alpha(0.18),
                toast_bg: Color::hex(0x2B303A),
                toast_fg: Color::hex(0xECEFF4),
            }
        } else {
            Self {
                sidebar: Color::hex(0xECEEF1),
                canvas: Color::hex(0xF6F7F9),
                group: Color::hex(0xFFFFFF),
                group_edge: Color::hex(0x000000).alpha(0.06),
                recessed: Color::hex(0xF4F5F8),
                separator: Color::hex(0x000000).alpha(0.055),
                hover: Color::hex(0x000000).alpha(0.032),
                nav_active: Color::hex(0x000000).alpha(0.065),
                seg_track: Color::hex(0xE6E9EE),
                seg_active: Color::hex(0xFFFFFF),
                seg_edge: Color::hex(0x000000).alpha(0.07),
                switch_off: Color::hex(0x000000).alpha(0.13),
                switch_knob: Color::hex(0xFFFFFF),
                text: Color::hex(0x22252C),
                text_muted: Color::hex(0x606773),
                text_dim: Color::hex(0x959CA8),
                accent: Color::hex(0x2B66D2),
                accent_fill: Color::hex(0x2B66D2),
                danger: Color::hex(0xC2373A),
                danger_fill: Color::hex(0xC2373A),
                sage: Color::hex(0x16805F),
                warning: Color::hex(0x9A6200),
                scrollbar: Color::hex(0x000000).alpha(0.15),
                toast_bg: Color::hex(0x24272E),
                toast_fg: Color::hex(0xFBFBFC),
            }
        }
    }
}

const SIDEBAR_W: f32 = 202.0;
const TOP_BAR_H: f32 = 56.0;
const FOOTER_H: f32 = 52.0;
const GROUP_RADIUS: f32 = 10.0;
const PAD_X: f32 = 22.0;

pub fn render_app(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
) -> Vec<HitRegion> {
    let theme = Theme::for_mode(state.dark);
    let bounds = frame.bounds();
    let mut hits: Vec<HitRegion> = Vec::with_capacity(96);

    let sidebar_w = SIDEBAR_W.min(bounds.w * 0.25);
    let sidebar_rect = Rect::new(0.0, 0.0, sidebar_w, bounds.h);
    let main_rect = Rect::new(sidebar_w, 0.0, (bounds.w - sidebar_w).max(0.0), bounds.h);

    frame.rect(sidebar_rect, theme.sidebar);
    frame.rect(main_rect, theme.canvas);

    // Draggable top titlebar zone (clear of macOS traffic lights)
    hits.push(HitRegion {
        rect: Rect::new(78.0, 0.0, (bounds.w - 78.0).max(0.0), 40.0),
        action: HitAction::TitlebarDrag,
        clickable: false,
    });

    draw_sidebar(frame, state, icons, theme, sidebar_rect, &mut hits);

    // Reset viewport trackers each frame
    state.master_viewport = Rect::default();
    state.detail_viewport = Rect::default();
    state.page_viewport = Rect::default();

    match state.page {
        Page::Skills => draw_skills_studio(frame, state, icons, theme, main_rect, &mut hits),
        Page::Mcp => draw_mcp_hub(frame, state, icons, theme, main_rect, &mut hits),
        Page::Guide => draw_guide_page(frame, state, theme, main_rect, &mut hits),
        Page::Maintenance => draw_maintenance_page(frame, state, icons, theme, main_rect, &mut hits),
    }

    // Quiet floating toast
    if let Some(toast) = &state.toast {
        let tw = (frame.measure(FontKind::Ui, 12.0, &toast.text) + 32.0).min(main_rect.w - 48.0);
        let th = 32.0;
        let bottom_offset = if state.page == Page::Maintenance {
            FOOTER_H + 12.0
        } else {
            16.0
        };
        let tr = Rect::new(
            main_rect.x + (main_rect.w - tw) * 0.5,
            main_rect.bottom() - bottom_offset - th,
            tw,
            th,
        );
        let bg = if toast.is_error {
            theme.danger_fill
        } else {
            theme.toast_bg
        };
        frame.shadow(tr, 8.0, 12.0, 3.0, Color::hex(0x000000).alpha(0.18), None);
        frame.rounded(tr, bg, 8.0);
        let lw = frame.measure(FontKind::Ui, 12.0, &toast.text);
        frame.text(
            FontKind::Ui,
            12.0,
            tr.x + (tr.w - lw) * 0.5,
            center_baseline(frame, FontKind::Ui, 12.0, tr),
            &toast.text,
            theme.toast_fg,
            tr,
        );
        hits.push(HitRegion {
            rect: tr,
            action: HitAction::DismissToast,
            clickable: true,
        });
    }

    // Centered native-style modal confirmation dialog for sensitive operations
    if let Some(dialog) = state.confirm_dialog.clone() {
        hits.clear();
        draw_confirm_dialog(frame, &dialog, state.cursor, state.dark, theme, bounds, &mut hits);
    }

    hits
}

fn draw_sidebar(
    frame: &mut Frame<'_>,
    state: &AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    rect: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let pad = 12.0;
    let scale = frame.scale();

    // Brand mark below macOS traffic lights
    let brand_y = 48.0;
    draw_square_icon(frame, icons, "vibeclean", pad + 6.0, brand_y, 22.0, scale, rect);
    let brand_r = Rect::new(pad + 35.0, brand_y, rect.w - pad - 44.0, 22.0);
    frame.text(
        FontKind::Ui,
        14.0,
        brand_r.x,
        center_baseline(frame, FontKind::Ui, 14.0, brand_r),
        "vibeclean",
        theme.text,
        rect,
    );

    let (skill_cnt, mcp_cnt, drift_cnt, cache_label) = if let Some(r) = &state.report {
        let total_cache = r.total_ai_cache_bytes + r.total_dev_cache_bytes;
        let cl = if total_cache > 0 {
            format_bytes(total_cache)
        } else if !r.sizes_ready {
            "…".to_string()
        } else {
            String::new()
        };
        (
            r.skill_families.len().to_string(),
            r.mcp_families.len().to_string(),
            r.drift_issue_count,
            cl,
        )
    } else {
        (String::new(), String::new(), 0, String::new())
    };

    // Primary Studio Navigation
    let nav_y = 86.0;
    let nav_h = 33.0;
    let nav_gap = 3.0;
    let primary_items = [
        (Page::Skills, "Skills", skill_cnt, false),
        (Page::Mcp, "MCP", mcp_cnt, false),
        (
            Page::Guide,
            "诊断",
            if drift_cnt > 0 {
                drift_cnt.to_string()
            } else {
                String::new()
            },
            drift_cnt > 0,
        ),
    ];

    for (i, (page, label, meta, alert)) in primary_items.into_iter().enumerate() {
        let r = Rect::new(
            pad,
            nav_y + i as f32 * (nav_h + nav_gap),
            rect.w - pad * 2.0,
            nav_h,
        );
        draw_sidebar_item(frame, r, page, label, &meta, alert, state, theme, hits);
    }

    // Quiet secondary section for disk cleanup & uninstall
    let sec_y = nav_y + 3.0 * (nav_h + nav_gap) + 18.0;
    frame.rect(
        Rect::new(pad + 6.0, sec_y, rect.w - pad * 2.0 - 12.0, 1.0),
        theme.separator,
    );
    frame.text(
        FontKind::Ui,
        10.5,
        pad + 10.0,
        sec_y + 20.0,
        "辅助工具",
        theme.text_dim,
        rect,
    );
    let maint_r = Rect::new(pad, sec_y + 28.0, rect.w - pad * 2.0, nav_h);
    draw_sidebar_item(
        frame,
        maint_r,
        Page::Maintenance,
        "空间维护",
        &cache_label,
        false,
        state,
        theme,
        hits,
    );

    // Bottom utility icons (refresh + appearance half-circle)
    let util_y = rect.h - 40.0;
    let btn_sz = 28.0;

    let refresh_r = Rect::new(pad + 2.0, util_y, btn_sz, btn_sz);
    if refresh_r.contains(state.cursor.0, state.cursor.1) {
        frame.rounded(refresh_r, theme.hover, 6.0);
    }
    draw_refresh_icon(
        frame,
        (refresh_r.x + btn_sz * 0.5, refresh_r.y + btn_sz * 0.5),
        theme.text_muted,
        refresh_r,
    );
    hits.push(HitRegion {
        rect: refresh_r,
        action: HitAction::Rescan,
        clickable: true,
    });

    let theme_r = Rect::new(refresh_r.right() + 4.0, util_y, btn_sz, btn_sz);
    if theme_r.contains(state.cursor.0, state.cursor.1) {
        frame.rounded(theme_r, theme.hover, 6.0);
    }
    draw_theme_icon(
        frame,
        (theme_r.x + btn_sz * 0.5, theme_r.y + btn_sz * 0.5),
        state.dark,
        theme.text_muted,
        theme_r,
    );
    hits.push(HitRegion {
        rect: theme_r,
        action: HitAction::ToggleTheme,
        clickable: true,
    });

    if state.scanning {
        let nr = Rect::new(theme_r.right() + 8.0, util_y, 80.0, btn_sz);
        frame.text(
            FontKind::Ui,
            11.0,
            nr.x,
            center_baseline(frame, FontKind::Ui, 11.0, nr),
            "扫描中…",
            theme.text_dim,
            nr,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar_item(
    frame: &mut Frame<'_>,
    r: Rect,
    page: Page,
    label: &str,
    meta: &str,
    alert: bool,
    state: &AppState,
    theme: Theme,
    hits: &mut Vec<HitRegion>,
) {
    let active = state.page == page;
    let hovered = r.contains(state.cursor.0, state.cursor.1);
    if active {
        frame.rounded(r, theme.nav_active, 7.0);
    } else if hovered {
        frame.rounded(r, theme.hover, 7.0);
    }

    let ic = if active { theme.text } else { theme.text_muted };
    draw_nav_icon(frame, page, (r.x + 16.0, r.y + r.h * 0.5), ic, r);

    frame.text(
        FontKind::Ui,
        13.0,
        r.x + 31.0,
        center_baseline(frame, FontKind::Ui, 13.0, r),
        label,
        if active { theme.text } else { theme.text_muted },
        r,
    );

    if !meta.is_empty() {
        let mw = frame.measure(FontKind::Mono, 11.0, meta);
        let mx = r.right() - 10.0 - mw;
        frame.text(
            FontKind::Mono,
            11.0,
            mx,
            center_baseline(frame, FontKind::Mono, 11.0, r),
            meta,
            if alert { theme.warning } else { theme.text_dim },
            r,
        );
        if alert {
            frame.rounded(
                Rect::new(mx - 9.0, r.y + r.h * 0.5 - 2.5, 5.0, 5.0),
                theme.warning,
                2.5,
            );
        }
    }

    hits.push(HitRegion {
        rect: r,
        action: HitAction::Nav(page),
        clickable: true,
    });
}

// ============================================================================
// PAGE 1: SKILLS STUDIO (TWO-TIER: DIRECTORY -> CONTAINER MASTER-DETAIL)
// ============================================================================

fn draw_search_input(
    frame: &mut Frame<'_>,
    state: &AppState,
    theme: Theme,
    search_box: Rect,
    placeholder: &str,
    clip: Rect,
    hits: &mut Vec<HitRegion>,
) {
    frame.rounded(search_box, theme.recessed, 7.0);
    if state.search_focused {
        frame.stroke(
            &rounded_outline(search_box.x, search_box.y, search_box.w, search_box.h, 7.0),
            1.2,
            theme.accent.alpha(0.75),
            clip,
        );
    } else {
        frame.stroke(
            &rounded_outline(search_box.x, search_box.y, search_box.w, search_box.h, 7.0),
            1.0,
            theme.group_edge,
            clip,
        );
    }
    let mcx = search_box.x + 13.0;
    let mcy = search_box.y + search_box.h * 0.5;
    frame.stroke(
        &[
            Stroke::Circle(mcx - 1.0, mcy - 1.0, 4.2),
            Stroke::Line(mcx + 2.1, mcy + 2.1, mcx + 5.0, mcy + 5.0),
        ],
        1.25,
        theme.text_dim,
        search_box,
    );

    let text_x = search_box.x + 25.0;
    let clear_room = if state.search_query.is_empty() { 8.0 } else { 26.0 };
    let text_w = (search_box.right() - clear_room - text_x).max(40.0);
    let qclip = Rect::new(text_x, search_box.y, text_w, search_box.h);
    let baseline = center_baseline(frame, FontKind::Ui, 12.0, search_box);
    if state.search_query.is_empty() {
        let ph = if state.search_focused {
            "输入关键词搜索…"
        } else {
            placeholder
        };
        frame.text(FontKind::Ui, 12.0, text_x, baseline, ph, theme.text_dim, qclip);
        if state.search_focused {
            frame.rect_clipped(
                Rect::new(text_x, search_box.y + 6.0, 1.3, search_box.h - 12.0),
                theme.accent,
                0.5,
                qclip,
            );
        }
    } else {
        let end_x = frame.text(
            FontKind::Ui,
            12.0,
            text_x,
            baseline,
            &state.search_query,
            theme.text,
            qclip,
        );
        if state.search_focused {
            frame.rect_clipped(
                Rect::new(
                    (end_x + 1.0).min(qclip.right() - 2.0),
                    search_box.y + 6.0,
                    1.3,
                    search_box.h - 12.0,
                ),
                theme.accent,
                0.5,
                qclip,
            );
        }
        let clr_r = Rect::new(search_box.right() - 22.0, search_box.y + 4.0, 20.0, 20.0);
        if clr_r.contains(state.cursor.0, state.cursor.1) {
            frame.rounded(clr_r, theme.hover, 10.0);
        }
        let cx = clr_r.x + 10.0;
        let cy = clr_r.y + 10.0;
        frame.stroke(
            &[
                Stroke::Line(cx - 3.2, cy - 3.2, cx + 3.2, cy + 3.2),
                Stroke::Line(cx + 3.2, cy - 3.2, cx - 3.2, cy + 3.2),
            ],
            1.2,
            theme.text_dim,
            clr_r,
        );
        hits.push(HitRegion {
            rect: clr_r,
            action: HitAction::ClearSearch,
            clickable: true,
        });
    }
    hits.push(HitRegion {
        rect: Rect::new(
            search_box.x,
            search_box.y,
            search_box.w - clear_room + 4.0,
            search_box.h,
        ),
        action: HitAction::FocusSearch,
        clickable: true,
    });
}

fn draw_skills_studio(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    area: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let top_r = Rect::new(area.x, area.y, area.w, TOP_BAR_H);

    // Level 1 Directory Overview (default when no container is opened and global search is empty)
    if state.selected_container_id.is_none() && state.search_query.trim().is_empty() {
        let title_box = Rect::new(area.x + PAD_X, area.y + 15.0, 200.0, 30.0);
        frame.text(
            FontKind::Ui,
            16.0,
            title_box.x,
            center_baseline(frame, FontKind::Ui, 16.0, title_box),
            "Skills",
            theme.text,
            top_r,
        );

        let search_w = 228.0_f32.min((area.w - 220.0).max(140.0));
        let search_box = Rect::new(area.right() - PAD_X - search_w, area.y + 16.0, search_w, 28.0);
        draw_search_input(
            frame,
            state,
            theme,
            search_box,
            "搜索  ⌘F",
            top_r,
            hits,
        );

        let viewport = Rect::new(
            area.x,
            area.y + TOP_BAR_H,
            area.w,
            (area.h - TOP_BAR_H).max(120.0),
        );
        state.page_viewport = viewport;

        if state.scanning || state.report.is_none() {
            draw_empty(frame, viewport, "正在深度扫描客户端与项目目录的 Skills…", theme);
            return;
        }

        draw_skills_directory(frame, state, icons, theme, viewport, hits);
        return;
    }

    // Level 2: Inside a selected Harness/Vault/Project container, OR Global Search Results
    let scale = frame.scale();
    if let Some(container) = state.selected_container().cloned() {
        // Clickable back breadcrumb: ‹ Skills 库  /  [icon] ContainerName  (N)
        let back_lbl = "‹ Skills";
        let bw = frame.measure(FontKind::Ui, 13.0, back_lbl) + 14.0;
        let back_r = Rect::new(area.x + PAD_X - 6.0, area.y + 16.0, bw, 28.0);
        if back_r.contains(state.cursor.0, state.cursor.1) {
            frame.rounded(back_r, theme.hover, 6.5);
        }
        frame.text(
            FontKind::Ui,
            13.0,
            back_r.x + 7.0,
            center_baseline(frame, FontKind::Ui, 13.0, back_r),
            back_lbl,
            theme.accent,
            top_r,
        );
        hits.push(HitRegion {
            rect: back_r,
            action: HitAction::BackToContainers,
            clickable: true,
        });

        let slash_x = back_r.right() + 4.0;
        frame.text(
            FontKind::Ui,
            14.0,
            slash_x,
            center_baseline(frame, FontKind::Ui, 14.0, back_r),
            "/",
            theme.text_dim,
            top_r,
        );

        let icon_x = slash_x + 14.0;
        draw_square_icon(
            frame,
            icons,
            &container.icon_id,
            icon_x,
            area.y + 20.0,
            20.0,
            scale,
            top_r,
        );

        let name_x = icon_x + 26.0;
        let title_after = frame.text(
            FontKind::Ui,
            15.5,
            name_x,
            center_baseline(frame, FontKind::Ui, 15.5, back_r),
            &container.title,
            theme.text,
            top_r,
        );

        let cnt_s = format!("{} 个", container.skills.len());
        frame.text(
            FontKind::Mono,
            11.5,
            title_after + 8.0,
            center_baseline(frame, FontKind::Mono, 11.5, back_r),
            &cnt_s,
            theme.text_dim,
            top_r,
        );

        // Top-right: path + Finder button
        let finder_r = Rect::new(area.right() - PAD_X - 54.0, area.y + 17.0, 54.0, 26.0);
        draw_ghost_button(
            frame,
            finder_r,
            "Finder",
            state.cursor,
            theme,
            hits,
            HitAction::RevealPath(container.root_path.clone()),
        );
        let path_max = (finder_r.x - 12.0 - (title_after + 68.0)).max(0.0);
        if path_max > 60.0 {
            let ps = truncate_text(frame, FontKind::Mono, 11.0, &container.subtitle, path_max);
            let pw = frame.measure(FontKind::Mono, 11.0, &ps);
            frame.text(
                FontKind::Mono,
                11.0,
                finder_r.x - 10.0 - pw,
                center_baseline(frame, FontKind::Mono, 11.0, back_r),
                &ps,
                theme.text_dim,
                top_r,
            );
        }
    } else {
        // Global search results header
        let back_lbl = "‹ 返回目录";
        let bw = frame.measure(FontKind::Ui, 13.0, back_lbl) + 14.0;
        let back_r = Rect::new(area.x + PAD_X - 6.0, area.y + 16.0, bw, 28.0);
        if back_r.contains(state.cursor.0, state.cursor.1) {
            frame.rounded(back_r, theme.hover, 6.5);
        }
        frame.text(
            FontKind::Ui,
            13.0,
            back_r.x + 7.0,
            center_baseline(frame, FontKind::Ui, 13.0, back_r),
            back_lbl,
            theme.accent,
            top_r,
        );
        hits.push(HitRegion {
            rect: back_r,
            action: HitAction::ClearSearch,
            clickable: true,
        });

        let res_title = format!("全局搜索（{} 项匹配）", state.filtered_skill_indices.len());
        frame.text(
            FontKind::Ui,
            14.5,
            back_r.right() + 10.0,
            center_baseline(frame, FontKind::Ui, 14.5, back_r),
            &res_title,
            theme.text,
            top_r,
        );
    }

    let body = Rect::new(
        area.x + PAD_X,
        area.y + TOP_BAR_H + 4.0,
        (area.w - PAD_X * 2.0).max(200.0),
        (area.h - TOP_BAR_H - 22.0).max(120.0),
    );

    if state.scanning || state.report.is_none() {
        draw_empty(frame, body, "正在深度扫描全机 Skills 与 Frontmatter…", theme);
        return;
    }

    let master_w = (body.w * 0.34).clamp(260.0, 340.0);
    let gap = 16.0;
    let master_rect = Rect::new(body.x, body.y, master_w, body.h);
    let detail_rect = Rect::new(
        master_rect.right() + gap,
        body.y,
        (body.w - master_w - gap).max(240.0),
        body.h,
    );

    state.master_viewport = master_rect;
    state.detail_viewport = detail_rect;

    // Left Master List (scoped to opened container, or global search results)
    draw_skill_master_list(frame, state, icons, theme, master_rect, hits);

    // Right Detail Studio Sheet
    draw_skill_detail_pane(frame, state, icons, theme, detail_rect, hits);
}

fn draw_skills_directory(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    viewport: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let Some(report) = state.report.clone() else {
        return;
    };
    let harness_list: Vec<&SkillContainer> = report
        .skill_containers
        .iter()
        .filter(|c| c.kind == ContainerKind::Harness)
        .collect();
    let project_list: Vec<&SkillContainer> = report
        .skill_containers
        .iter()
        .filter(|c| c.kind == ContainerKind::Project)
        .collect();

    if harness_list.is_empty() && project_list.is_empty() {
        draw_empty(frame, viewport, "未在本机客户端或项目目录中发现 Skills", theme);
        return;
    }

    let content_x = viewport.x + PAD_X;
    let content_w = (viewport.w - PAD_X * 2.0).max(240.0);
    let row_h = 54.0;
    let sec1_h = if harness_list.is_empty() {
        0.0
    } else {
        26.0 + harness_list.len() as f32 * row_h + 24.0
    };
    let sec2_h = if project_list.is_empty() {
        0.0
    } else {
        26.0 + project_list.len() as f32 * row_h + 24.0
    };
    let total_h = 8.0 + sec1_h + sec2_h + 16.0;
    state.page_max_scroll = (total_h - viewport.h).max(0.0);
    state.page_scroll_y = state.page_scroll_y.clamp(0.0, state.page_max_scroll);

    let scroll_y = state.page_scroll_y;
    let cursor = state.cursor;
    let scale = frame.scale();

    frame.within(viewport, |frame| {
        let mut y = viewport.y + 8.0 - scroll_y;

        if !harness_list.is_empty() {
            frame.text(
                FontKind::Ui,
                11.5,
                content_x + 4.0,
                y + 14.0,
                "全局客户端",
                theme.text_dim,
                viewport,
            );
            let meta_right = format!("{} 项 · ~{} t", harness_list.len(), report.global_l1_tokens);
            let mw = frame.measure(FontKind::Mono, 11.0, &meta_right);
            frame.text(
                FontKind::Mono,
                11.0,
                content_x + content_w - mw - 4.0,
                y + 14.0,
                &meta_right,
                theme.text_dim,
                viewport,
            );
            y += 24.0;

            draw_container_group(
                frame,
                &harness_list,
                icons,
                theme,
                Rect::new(content_x, y, content_w, harness_list.len() as f32 * row_h),
                row_h,
                scale,
                cursor,
                viewport,
                hits,
            );
            y += harness_list.len() as f32 * row_h + 24.0;
        }

        if !project_list.is_empty() {
            frame.text(
                FontKind::Ui,
                11.5,
                content_x + 4.0,
                y + 14.0,
                "项目目录",
                theme.text_dim,
                viewport,
            );
            let meta_right = format!("{} 项", project_list.len());
            let mw = frame.measure(FontKind::Mono, 11.0, &meta_right);
            frame.text(
                FontKind::Mono,
                11.0,
                content_x + content_w - mw - 4.0,
                y + 14.0,
                &meta_right,
                theme.text_dim,
                viewport,
            );
            y += 24.0;

            draw_container_group(
                frame,
                &project_list,
                icons,
                theme,
                Rect::new(content_x, y, content_w, project_list.len() as f32 * row_h),
                row_h,
                scale,
                cursor,
                viewport,
                hits,
            );
        }
    });

    draw_scrollbar(
        frame,
        viewport,
        state.page_scroll_y,
        state.page_max_scroll,
        total_h,
        theme,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_container_group(
    frame: &mut Frame<'_>,
    containers: &[&SkillContainer],
    icons: &mut IconAtlas,
    theme: Theme,
    rect: Rect,
    row_h: f32,
    scale: f32,
    cursor: (f32, f32),
    viewport: Rect,
    hits: &mut Vec<HitRegion>,
) {
    frame.rect_clipped(rect, theme.group, GROUP_RADIUS, viewport);
    frame.stroke(
        &rounded_outline(rect.x, rect.y, rect.w, rect.h, GROUP_RADIUS),
        1.0,
        theme.group_edge,
        viewport,
    );

    for (i, c) in containers.iter().enumerate() {
        let rr = Rect::new(rect.x, rect.y + i as f32 * row_h, rect.w, row_h);
        if rr.bottom() < viewport.y || rr.y > viewport.bottom() {
            continue;
        }
        if viewport.contains(cursor.0, cursor.1) && rr.contains(cursor.0, cursor.1) {
            frame.rect_clipped(rr, theme.hover, 0.0, viewport);
        }
        if i + 1 < containers.len() {
            frame.rect_clipped(
                Rect::new(rr.x + 56.0, rr.bottom() - 1.0, rr.w - 72.0, 1.0),
                theme.separator,
                0.0,
                viewport,
            );
        }

        draw_square_icon(
            frame,
            icons,
            &c.icon_id,
            rr.x + 16.0,
            rr.y + (row_h - 28.0) * 0.5,
            28.0,
            scale,
            viewport,
        );

        // Right side: clean count + optional conflict dot + chevron
        let chev_x = rr.right() - 18.0;
        draw_chevron_right(frame, chev_x, rr.y + row_h * 0.5, theme.text_dim, viewport);

        let cnt_s = format!("{}", c.skills.len());
        let cw = frame.measure(FontKind::Mono, 12.0, &cnt_s);
        let mut right_x = rr.right() - 34.0 - cw;
        frame.text(
            FontKind::Mono,
            12.0,
            right_x,
            center_baseline(frame, FontKind::Mono, 12.0, rr),
            &cnt_s,
            theme.text_muted,
            viewport,
        );

        if c.issue_count > 0 {
            let iss_s = format!("{} 异常", c.issue_count);
            let iw = frame.measure(FontKind::Ui, 11.0, &iss_s);
            right_x -= iw + 16.0;
            frame.text(
                FontKind::Ui,
                11.0,
                right_x,
                center_baseline(frame, FontKind::Ui, 11.0, rr),
                &iss_s,
                theme.warning,
                viewport,
            );
            frame.rounded(
                Rect::new(right_x - 9.0, rr.y + row_h * 0.5 - 2.5, 5.0, 5.0),
                theme.warning,
                2.5,
            );
        }

        // Left text block: clean title + clean path only
        let tx = rr.x + 56.0;
        let max_w = (right_x - 20.0 - tx).max(80.0);
        let title_s = truncate_text(frame, FontKind::Ui, 13.5, &c.title, max_w);
        frame.text(FontKind::Ui, 13.5, tx, rr.y + 23.0, &title_s, theme.text, viewport);

        let sub_s = truncate_text(frame, FontKind::Mono, 11.0, &c.subtitle, max_w);
        frame.text(
            FontKind::Mono,
            11.0,
            tx,
            rr.y + 41.0,
            &sub_s,
            theme.text_dim,
            viewport,
        );

        hits.push(HitRegion {
            rect: rr.intersect(viewport),
            action: HitAction::OpenContainer(c.id.clone()),
            clickable: true,
        });
    }
}

fn draw_skill_master_list(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    rect: Rect,
    hits: &mut Vec<HitRegion>,
) {
    frame.rounded(rect, theme.group, GROUP_RADIUS);
    frame.stroke(
        &rounded_outline(rect.x, rect.y, rect.w, rect.h, GROUP_RADIUS),
        1.0,
        theme.group_edge,
        rect,
    );

    let search_h = 44.0;
    let search_box = Rect::new(rect.x + 10.0, rect.y + 8.0, rect.w - 20.0, 28.0);
    let ph = match state.selected_container() {
        Some(c) => format!("在 {} 中筛选  ⌘F", c.title),
        None => "搜索全部 Skills  ⌘F".to_string(),
    };
    draw_search_input(frame, state, theme, search_box, &ph, rect, hits);

    frame.rect(
        Rect::new(rect.x + 1.0, rect.y + search_h - 1.0, rect.w - 2.0, 1.0),
        theme.separator,
    );

    let list_rect = Rect::new(rect.x, rect.y + search_h, rect.w, (rect.h - search_h).max(40.0));
    state.master_viewport = list_rect;

    let Some(report) = state.report.clone() else {
        return;
    };

    let row_h = 54.0;
    let cursor = state.cursor;
    let scale = frame.scale();

    // Mode A: Scoped to an opened Harness / Vault / Project container
    if let Some(container) = state.selected_container().cloned() {
        let count = state.filtered_container_skill_indices.len();
        if count == 0 {
            let msg = if !state.search_query.is_empty() {
                "此目录内没有匹配的 Skill"
            } else {
                "此目录下暂无 Skills"
            };
            draw_empty(frame, list_rect, msg, theme);
            state.master_max_scroll = 0.0;
            state.master_scroll_y = 0.0;
            return;
        }

        let total_h = count as f32 * row_h;
        state.master_max_scroll = (total_h - list_rect.h).max(0.0);
        state.master_scroll_y = state.master_scroll_y.clamp(0.0, state.master_max_scroll);
        let scroll_y = state.master_scroll_y;
        let sel_dir = state.selected_skill_dir.as_ref();
        let sel_name = state.selected_skill_name.as_deref();

        frame.within(list_rect.inset(1.0, 1.0), |frame| {
            for (i, &skill_idx) in state.filtered_container_skill_indices.iter().enumerate() {
                let y = list_rect.y + i as f32 * row_h - scroll_y;
                if y + row_h < list_rect.y || y > list_rect.bottom() {
                    continue;
                }
                let Some(skill) = container.skills.get(skill_idx) else {
                    continue;
                };
                let fam = report
                    .skill_families
                    .iter()
                    .find(|f| f.name.eq_ignore_ascii_case(&skill.name));
                let fam_status = fam.map(|f| f.status).unwrap_or(DriftStatus::Unified);

                let r = Rect::new(list_rect.x, y, list_rect.w, row_h);
                let selected = sel_dir
                    .map(|d| d == &skill.dir)
                    .unwrap_or_else(|| sel_name == Some(skill.name.as_str()));
                let hovered = list_rect.contains(cursor.0, cursor.1) && r.contains(cursor.0, cursor.1);

                if selected {
                    frame.rect_clipped(r, theme.nav_active, 0.0, list_rect);
                    frame.rect_clipped(
                        Rect::new(r.x + 1.0, r.y + 10.0, 2.5, r.h - 20.0),
                        theme.accent,
                        1.2,
                        list_rect,
                    );
                } else if hovered {
                    frame.rect_clipped(r, theme.hover, 0.0, list_rect);
                }
                if i + 1 < count {
                    frame.rect_clipped(
                        Rect::new(r.x + 16.0, r.bottom() - 1.0, r.w - 28.0, 1.0),
                        theme.separator,
                        0.0,
                        list_rect,
                    );
                }

                let is_proj_container = container.kind == ContainerKind::Project;
                let (status_s, status_col) = if skill.external_git_symlink {
                    ("外链风险".to_string(), theme.danger)
                } else if skill.duplicate_of.is_some() {
                    ("仓内可合并".to_string(), theme.text_muted)
                } else if is_proj_container {
                    // Project containers stay calm: never show global harness drift as a red project error!
                    match fam_status {
                        DriftStatus::ProjectLocalDup { .. } => ("仓内可合并".to_string(), theme.text_muted),
                        _ => (format!("~{}t", skill.meta.l1_tokens), theme.text_dim),
                    }
                } else {
                    match fam_status {
                        DriftStatus::Diverged => ("全局分叉".to_string(), theme.danger),
                        DriftStatus::Duplicate => ("全局重复".to_string(), theme.warning),
                        DriftStatus::Incomplete => ("缺摘要".to_string(), theme.text_dim),
                        _ => (format!("~{}t", skill.meta.l1_tokens), theme.text_dim),
                    }
                };
                let sw = frame.measure(FontKind::Mono, 11.0, &status_s);
                frame.text(
                    FontKind::Mono,
                    11.0,
                    r.right() - 12.0 - sw,
                    r.y + 23.0,
                    &status_s,
                    status_col,
                    list_rect,
                );

                let tx = r.x + 16.0;
                let name_max_w = (r.right() - sw - 22.0 - tx).max(40.0);
                let name_s = truncate_text(frame, FontKind::Ui, 13.0, &skill.name, name_max_w);
                frame.text(FontKind::Ui, 13.0, tx, r.y + 23.0, &name_s, theme.text, list_rect);

                // Second line: concise 1-line summary (gives real context instead of repeating .agents ⇄ .claude)
                let sub_raw = skill
                    .meta
                    .description
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        if !skill.meta.body_preview.is_empty() {
                            Some(skill.meta.body_preview.as_str())
                        } else {
                            None
                        }
                    })
                    .unwrap_or(&skill.display_source);
                let sub_s = truncate_text(frame, FontKind::Ui, 11.0, sub_raw, (r.right() - 14.0 - tx).max(40.0));
                frame.text(
                    FontKind::Ui,
                    11.0,
                    tx,
                    r.y + 41.0,
                    &sub_s,
                    theme.text_dim,
                    list_rect,
                );

                hits.push(HitRegion {
                    rect: r.intersect(list_rect),
                    action: HitAction::SelectContainerSkill {
                        name: skill.name.clone(),
                        dir: skill.dir.clone(),
                    },
                    clickable: true,
                });
            }
        });

        draw_scrollbar(frame, list_rect, state.master_scroll_y, state.master_max_scroll, total_h, theme);
        return;
    }

    // Mode B: Global cross-container search results
    let count = state.filtered_skill_indices.len();
    if count == 0 {
        draw_empty(frame, list_rect, "没有匹配的 Skill", theme);
        state.master_max_scroll = 0.0;
        state.master_scroll_y = 0.0;
        return;
    }

    let total_h = count as f32 * row_h;
    state.master_max_scroll = (total_h - list_rect.h).max(0.0);
    state.master_scroll_y = state.master_scroll_y.clamp(0.0, state.master_max_scroll);
    let scroll_y = state.master_scroll_y;
    let selected_name = state.selected_skill_name.as_deref();

    frame.within(list_rect.inset(1.0, 1.0), |frame| {
        for (i, &fam_idx) in state.filtered_skill_indices.iter().enumerate() {
            let y = list_rect.y + i as f32 * row_h - scroll_y;
            if y + row_h < list_rect.y || y > list_rect.bottom() {
                continue;
            }
            let Some(fam) = report.skill_families.get(fam_idx) else {
                continue;
            };
            let r = Rect::new(list_rect.x, y, list_rect.w, row_h);
            let selected = selected_name == Some(fam.name.as_str());
            let hovered = list_rect.contains(cursor.0, cursor.1) && r.contains(cursor.0, cursor.1);

            if selected {
                frame.rect_clipped(r, theme.nav_active, 0.0, list_rect);
                frame.rect_clipped(
                    Rect::new(r.x + 1.0, r.y + 10.0, 2.5, r.h - 20.0),
                    theme.accent,
                    1.2,
                    list_rect,
                );
            } else if hovered {
                frame.rect_clipped(r, theme.hover, 0.0, list_rect);
            }

            if i + 1 < count {
                frame.rect_clipped(
                    Rect::new(r.x + 48.0, r.bottom() - 1.0, r.w - 60.0, 1.0),
                    theme.separator,
                    0.0,
                    list_rect,
                );
            }

            draw_square_icon(
                frame,
                icons,
                &fam.icon_id,
                r.x + 14.0,
                r.y + (row_h - 24.0) * 0.5,
                24.0,
                scale,
                list_rect,
            );

            let (status_s, status_col) = match fam.status {
                DriftStatus::Diverged => ("全局分叉".to_string(), theme.danger),
                DriftStatus::Duplicate => ("全局重复".to_string(), theme.warning),
                DriftStatus::ProjectLocalDup { .. } => ("仓内可合并".to_string(), theme.text_muted),
                DriftStatus::ProjectMulti { .. } => (format!("~{}t", fam.l1_tokens), theme.text_dim),
                DriftStatus::Incomplete => ("缺摘要".to_string(), theme.text_dim),
                DriftStatus::Unified => (format!("~{}t", fam.l1_tokens), theme.text_dim),
            };
            let sw = frame.measure(FontKind::Mono, 11.0, &status_s);
            frame.text(
                FontKind::Mono,
                11.0,
                r.right() - 12.0 - sw,
                r.y + 23.0,
                &status_s,
                status_col,
                list_rect,
            );

            let tx = r.x + 48.0;
            let name_max_w = (r.right() - sw - 22.0 - tx).max(40.0);
            let name_s = truncate_text(frame, FontKind::Ui, 13.0, &fam.name, name_max_w);
            frame.text(FontKind::Ui, 13.0, tx, r.y + 23.0, &name_s, theme.text, list_rect);

            let mut places = Vec::new();
            for h in &fam.harness_labels {
                places.push(h.clone());
            }
            for p in fam.project_labels.iter().take(2) {
                places.push(p.clone());
            }
            if fam.project_labels.len() > 2 {
                places.push(format!("+{}项目", fam.project_labels.len() - 2));
            }
            let sep = if fam.symlink_count > 0 && fam.physical_count == 1 {
                " ⇄ "
            } else {
                " · "
            };
            let sub_raw = places.join(sep);
            let sub_max_w = (r.right() - 14.0 - tx).max(40.0);
            let sub_s = truncate_text(frame, FontKind::Ui, 11.0, &sub_raw, sub_max_w);
            frame.text(
                FontKind::Ui,
                11.0,
                tx,
                r.y + 41.0,
                &sub_s,
                theme.text_dim,
                list_rect,
            );

            hits.push(HitRegion {
                rect: r.intersect(list_rect),
                action: HitAction::SelectSkill(fam.name.clone()),
                clickable: true,
            });
        }
    });

    draw_scrollbar(frame, list_rect, state.master_scroll_y, state.master_max_scroll, total_h, theme);
}

fn draw_skill_detail_pane(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    rect: Rect,
    hits: &mut Vec<HitRegion>,
) {
    frame.rounded(rect, theme.group, GROUP_RADIUS);
    frame.stroke(
        &rounded_outline(rect.x, rect.y, rect.w, rect.h, GROUP_RADIUS),
        1.0,
        theme.group_edge,
        rect,
    );

    let Some(report) = state.report.clone() else {
        draw_empty(frame, rect, "在左侧选择一个 Skill 查看详情、分发与历史版本", theme);
        return;
    };
    let Some(fam) = state
        .selected_skill_name
        .as_deref()
        .and_then(|n| report.skill_families.iter().find(|f| f.name.eq_ignore_ascii_case(n)))
        .cloned()
    else {
        draw_empty(frame, rect, "在左侧选择一个 Skill 查看详情、分发与历史版本", theme);
        return;
    };
    let active_inst = state
        .active_skill_item()
        .unwrap_or_else(|| fam.instances[0].clone());

    let px = 20.0;
    let header_h = 92.0;

    // 1. Detail Header (Title + Context-Aware Status + Quick Actions)
    let title_y = rect.y + 28.0;
    let title_s = truncate_text(frame, FontKind::Ui, 16.0, &fam.name, (rect.w - 260.0).max(100.0));
    frame.text(FontKind::Ui, 16.0, rect.x + px, title_y, &title_s, theme.text, rect);

    let (st_text, st_col) = if active_inst.external_git_symlink {
        ("Git 外链风险 · 请在「分布」中实体化".to_string(), theme.danger)
    } else if let Some(p) = &active_inst.project_name {
        let same_proj_copies = fam
            .instances
            .iter()
            .filter(|i| i.project_name.as_deref() == Some(p.as_str()) && !i.is_symlink)
            .count();
        if same_proj_copies > 1 {
            (format!("{p} · 仓内 {same_proj_copies} 份副本"), theme.text_muted)
        } else {
            (format!("{p} · {}", active_inst.display_source), theme.text_dim)
        }
    } else {
        match fam.status {
            DriftStatus::Diverged => ("全局内容分叉".to_string(), theme.danger),
            DriftStatus::Duplicate => ("全局重复副本".to_string(), theme.warning),
            DriftStatus::Incomplete => ("缺少摘要".to_string(), theme.text_muted),
            _ => (active_inst.display_source.clone(), theme.text_dim),
        }
    };
    let st_s = truncate_text(frame, FontKind::Ui, 11.5, &st_text, (rect.w - 260.0).max(120.0));
    frame.text(
        FontKind::Ui,
        11.5,
        rect.x + px,
        rect.y + 46.0,
        &st_s,
        st_col,
        rect,
    );

    // Top-right action buttons
    let btn_y = rect.y + 15.0;
    let mut rx = rect.right() - px;

    if state.editor.active {
        let save_label = if state.editor.dirty { "保存 ⌘S" } else { "已保存" };
        let sw = frame.measure(FontKind::Ui, 12.0, save_label) + 22.0;
        rx -= sw;
        let save_r = Rect::new(rx, btn_y, sw, 26.0);
        frame.rounded(
            save_r,
            if state.editor.dirty {
                theme.accent_fill
            } else {
                theme.nav_active
            },
            6.5,
        );
        let lw = frame.measure(FontKind::Ui, 12.0, save_label);
        frame.text(
            FontKind::Ui,
            12.0,
            save_r.x + (save_r.w - lw) * 0.5,
            center_baseline(frame, FontKind::Ui, 12.0, save_r),
            save_label,
            if state.editor.dirty {
                Color::hex(0xFFFFFF)
            } else {
                theme.text_dim
            },
            save_r,
        );
        hits.push(HitRegion {
            rect: save_r,
            action: HitAction::SaveEditSkill,
            clickable: true,
        });

        rx -= 58.0;
        let cancel_r = Rect::new(rx, btn_y, 50.0, 26.0);
        draw_ghost_button(frame, cancel_r, "退出", state.cursor, theme, hits, HitAction::CancelEditSkill);
    } else {
        let finder_w = 54.0;
        rx -= finder_w;
        draw_ghost_button(
            frame,
            Rect::new(rx, btn_y, finder_w, 26.0),
            "Finder",
            state.cursor,
            theme,
            hits,
            HitAction::RevealPath(active_inst.skill_md_path.clone()),
        );

        let ext_w = 50.0;
        rx -= ext_w + 6.0;
        draw_ghost_button(
            frame,
            Rect::new(rx, btn_y, ext_w, 26.0),
            "打开",
            state.cursor,
            theme,
            hits,
            HitAction::OpenExternalSkill,
        );

        let edit_w = 56.0;
        rx -= edit_w + 6.0;
        let edit_r = Rect::new(rx, btn_y, edit_w, 26.0);
        frame.rounded(
            edit_r,
            if edit_r.contains(state.cursor.0, state.cursor.1) {
                theme.accent_fill.alpha(0.88)
            } else {
                theme.accent_fill
            },
            6.5,
        );
        let lw = frame.measure(FontKind::Ui, 12.0, "编辑");
        frame.text(
            FontKind::Ui,
            12.0,
            edit_r.x + (edit_r.w - lw) * 0.5,
            center_baseline(frame, FontKind::Ui, 12.0, edit_r),
            "编辑",
            Color::hex(0xFFFFFF),
            edit_r,
        );
        hits.push(HitRegion {
            rect: edit_r,
            action: HitAction::StartEditSkill,
            clickable: true,
        });
    }

    // 2. Detail Sub-tabs
    let tab_y = rect.y + 60.0;
    let tabs = [
        (DetailTab::Read, "正文"),
        (DetailTab::Sync, "分布"),
        (DetailTab::Versions, "版本"),
    ];
    let mut tx = rect.x + px;
    for (tab, label) in tabs {
        let lw = frame.measure(FontKind::Ui, 12.5, label);
        let tr = Rect::new(tx, tab_y, lw + 4.0, 28.0);
        let active = state.detail_tab == tab;
        let hovered = tr.contains(state.cursor.0, state.cursor.1);
        frame.text(
            FontKind::Ui,
            12.5,
            tr.x + 2.0,
            center_baseline(frame, FontKind::Ui, 12.5, tr),
            label,
            if active {
                theme.text
            } else if hovered {
                theme.text_muted
            } else {
                theme.text_dim
            },
            rect,
        );
        if active {
            frame.rounded(
                Rect::new(tr.x + 2.0, rect.y + header_h - 2.0, lw, 2.0),
                theme.accent,
                1.0,
            );
        }
        hits.push(HitRegion {
            rect: tr,
            action: HitAction::DetailTab(tab),
            clickable: true,
        });
        tx += lw + 22.0;
    }

    frame.rect(
        Rect::new(rect.x + 1.0, rect.y + header_h - 1.0, rect.w - 2.0, 1.0),
        theme.separator,
    );

    let content_rect = Rect::new(
        rect.x,
        rect.y + header_h,
        rect.w,
        (rect.h - header_h).max(40.0),
    );
    state.detail_viewport = content_rect;

    if state.editor.active {
        draw_inline_editor(frame, state, theme, content_rect, px, hits);
        return;
    }

    match state.detail_tab {
        DetailTab::Read => draw_skill_reader(frame, state, &fam, &active_inst, theme, content_rect, px, hits),
        DetailTab::Sync => draw_skill_sync_tab(frame, state, &fam, &active_inst, icons, theme, content_rect, px, hits),
        DetailTab::Versions => draw_skill_versions_tab(frame, state, &fam, theme, content_rect, px, hits),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_skill_reader(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    fam: &SkillFamily,
    inst: &SkillItem,
    theme: Theme,
    viewport: Rect,
    px: f32,
    hits: &mut Vec<HitRegion>,
) {
    let inner_w = (viewport.w - px * 2.0).max(120.0);
    let md_text = Arc::clone(&state.cached_skill_md_text);
    let doc_key = format!("{}::{}", inst.skill_md_path.display(), inst.meta.content_hash);
    let cursor = state.cursor;

    // 1. Metadata + Provenance heights (cached wrapped description lines!)
    let desc_w_px = (inner_w - 28.0).max(60.0).floor() as i32;
    if state.cached_desc_key.0 != doc_key || state.cached_desc_key.1 != desc_w_px {
        let inst_desc = inst
            .meta
            .description
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&fam.description);
        let desc_text = if inst_desc.is_empty() {
            "未在 YAML Frontmatter 中声明 description（建议补充触发词以便 Agent 准确调用）"
        } else {
            inst_desc
        };
        state.cached_desc_lines =
            wrap_text(frame, FontKind::Ui, 12.0, desc_text, desc_w_px as f32);
        state.cached_desc_key = (doc_key.clone(), desc_w_px);
    }
    let desc_lines_len = state.cached_desc_lines.len();

    let update_res = state
        .update_result
        .as_ref()
        .filter(|u| u.skill_name == fam.name)
        .cloned();
    let discover_cands = if state.discover_for.as_deref() == Some(fam.name.as_str()) {
        state.discover_candidates.clone()
    } else {
        Vec::new()
    };

    let update_extra_h = if update_res.is_some() { 34.0 } else { 0.0 };
    let discover_extra_h = if !discover_cands.is_empty() {
        26.0 + discover_cands.len().min(4) as f32 * 30.0
    } else {
        0.0
    };
    let meta_box_h =
        28.0 + desc_lines_len as f32 * 18.0 + 34.0 + 38.0 + update_extra_h + discover_extra_h;

    // 2. Layout full rich-text Markdown via isolated `winc-typeset` adapter (cached across frames!)
    let rich_h = state.rich_md.ensure_layout(
        frame,
        &doc_key,
        &md_text,
        inner_w,
        13.5,
        theme.text,
        theme.text_muted,
        theme.accent,
        theme.group,
        state.dark,
    );

    let total_h = 16.0 + meta_box_h + 22.0 + rich_h + 28.0;
    state.detail_max_scroll = (total_h - viewport.h).max(0.0);
    state.detail_scroll_y = state.detail_scroll_y.clamp(0.0, state.detail_max_scroll);
    let scroll_y = state.detail_scroll_y;
    let is_checking_update = state.update_checking_for.as_deref() == Some(fam.name.as_str());
    let is_discovering = state.discover_busy_for.as_deref() == Some(fam.name.as_str());

    let mut rich_hits: Vec<RichHit> = Vec::new();
    let clip = viewport.inset(1.0, 1.0);

    frame.within(clip, |frame| {
        let mut y = viewport.y + 16.0 - scroll_y;

        // Recessed L1 + Provenance card
        let meta_r = Rect::new(viewport.x + px, y, inner_w, meta_box_h);
        if meta_r.bottom() >= viewport.y && meta_r.y <= viewport.bottom() {
            frame.rect_clipped(meta_r, theme.recessed, 8.0, clip);
            frame.text(
                FontKind::Ui,
                11.0,
                meta_r.x + 14.0,
                meta_r.y + 20.0,
                "触发摘要",
                theme.text_dim,
                clip,
            );
            let mut dy = meta_r.y + 38.0;
            for line in &state.cached_desc_lines {
                frame.text(FontKind::Ui, 12.0, meta_r.x + 14.0, dy, line, theme.text, clip);
                dy += 18.0;
            }
            let extra_str = if inst.meta.extra_files.is_empty() {
                "仅 SKILL.md".to_string()
            } else {
                inst.meta.extra_files.join(" · ")
            };
            let metrics_line = format!(
                "约 {} tokens  ·  {} 行  ·  {}  ·  {}",
                inst.meta.l1_tokens,
                inst.meta.line_count,
                extra_str,
                shorten_home(&inst.skill_md_path)
            );
            let ms = truncate_text(frame, FontKind::Mono, 11.0, &metrics_line, inner_w - 28.0);
            frame.text(FontKind::Mono, 11.0, meta_r.x + 14.0, dy + 8.0, &ms, theme.text_dim, clip);
            dy += 22.0;

            // Hairline inside card separating L1 metadata from Provenance/Update bar
            frame.rect_clipped(
                Rect::new(meta_r.x + 14.0, dy, inner_w - 28.0, 1.0),
                theme.separator,
                0.0,
                clip,
            );
            dy += 10.0;

            // Provenance row: Known GitHub source -> Check Update; Unknown -> Smart Discover
            let prov_row = Rect::new(meta_r.x + 14.0, dy, inner_w - 28.0, 26.0);
            if let Some(origin) = &fam.origin {
                let mut right_x = prov_row.right();
                if origin.source_type == "github" && origin.source.contains('/') {
                    let lbl = if is_checking_update { "检查中…" } else { "检查更新" };
                    let bw = frame.measure(FontKind::Ui, 11.5, lbl) + 16.0;
                    right_x -= bw;
                    let btn_r = Rect::new(right_x, prov_row.y, bw, 24.0);
                    draw_ghost_button(
                        frame,
                        btn_r,
                        lbl,
                        cursor,
                        theme,
                        hits,
                        HitAction::CheckUpdate(fam.name.clone()),
                    );
                }

                let prefix = "来源  ";
                let pw = frame.measure(FontKind::Ui, 11.5, prefix);
                let base_y = center_baseline(frame, FontKind::Ui, 11.5, prov_row);
                frame.text(FontKind::Ui, 11.5, prov_row.x, base_y, prefix, theme.text_dim, clip);

                let src_text = origin.source.clone();
                let src_max = (right_x - 16.0 - (prov_row.x + pw)).max(60.0);
                let src_s = truncate_text(frame, FontKind::Mono, 11.5, &src_text, src_max * 0.65);
                let after_src = frame.text(
                    FontKind::Mono,
                    11.5,
                    prov_row.x + pw,
                    base_y,
                    &src_s,
                    theme.accent,
                    clip,
                );
                let link_r = Rect::new(prov_row.x + pw, prov_row.y, after_src - (prov_row.x + pw), 24.0);
                hits.push(HitRegion {
                    rect: link_r.intersect(clip),
                    action: HitAction::OpenUrl(origin.source_url.clone()),
                    clickable: true,
                });

                let via_s = match &origin.updated_at {
                    Some(d) => format!("（{} · {}）", origin.via, d),
                    None => format!("（{}）", origin.via),
                };
                let via_rem = (right_x - 10.0 - (after_src + 6.0)).max(0.0);
                if via_rem > 30.0 {
                    let vs = truncate_text(frame, FontKind::Ui, 11.0, &via_s, via_rem);
                    frame.text(FontKind::Ui, 11.0, after_src + 6.0, base_y, &vs, theme.text_dim, clip);
                }
            } else {
                let lbl = if is_discovering { "查找中…" } else { "查找来源" };
                let bw = frame.measure(FontKind::Ui, 11.5, lbl) + 18.0;
                let btn_r = Rect::new(prov_row.right() - bw, prov_row.y, bw, 24.0);
                frame.rect_clipped(
                    btn_r,
                    if btn_r.contains(cursor.0, cursor.1) {
                        theme.nav_active
                    } else {
                        theme.group
                    },
                    6.0,
                    clip,
                );
                frame.stroke(
                    &rounded_outline(btn_r.x, btn_r.y, btn_r.w, btn_r.h, 6.0),
                    1.0,
                    theme.group_edge,
                    clip,
                );
                let lw = frame.measure(FontKind::Ui, 11.5, lbl);
                frame.text(
                    FontKind::Ui,
                    11.5,
                    btn_r.x + (btn_r.w - lw) * 0.5,
                    center_baseline(frame, FontKind::Ui, 11.5, btn_r),
                    lbl,
                    theme.accent,
                    clip,
                );
                hits.push(HitRegion {
                    rect: btn_r.intersect(clip),
                    action: HitAction::SmartDiscoverOrigin(fam.name.clone()),
                    clickable: true,
                });

                frame.text(
                    FontKind::Ui,
                    11.5,
                    prov_row.x,
                    center_baseline(frame, FontKind::Ui, 11.5, prov_row),
                    "来源未知",
                    theme.text_dim,
                    clip,
                );
            }
            dy += 30.0;

            // Update check result banner (if checked for this skill)
            if let Some(u) = &update_res {
                let ur = Rect::new(meta_r.x + 14.0, dy, inner_w - 28.0, 28.0);
                if u.has_update {
                    let apply_lbl = "拉取上游更新";
                    let aw = frame.measure(FontKind::Ui, 11.5, apply_lbl) + 18.0;
                    let ar = Rect::new(ur.right() - aw, ur.y + 2.0, aw, 24.0);
                    frame.rect_clipped(ar, theme.accent_fill, 6.0, clip);
                    let lw = frame.measure(FontKind::Ui, 11.5, apply_lbl);
                    frame.text(
                        FontKind::Ui,
                        11.5,
                        ar.x + (ar.w - lw) * 0.5,
                        center_baseline(frame, FontKind::Ui, 11.5, ar),
                        apply_lbl,
                        Color::hex(0xFFFFFF),
                        clip,
                    );
                    hits.push(HitRegion {
                        rect: ar.intersect(clip),
                        action: HitAction::ApplyUpdate(fam.name.clone()),
                        clickable: true,
                    });

                    let msg = if u.commit_msg.is_empty() {
                        format!("发现上游新版 ({})", u.resolved_path)
                    } else {
                        format!("发现上游更新 · {} {} · {}", u.commit_sha, u.commit_date, u.commit_msg)
                    };
                    let ms = truncate_text(frame, FontKind::Ui, 11.5, &msg, (ar.x - 10.0 - ur.x).max(60.0));
                    frame.text(
                        FontKind::Ui,
                        11.5,
                        ur.x,
                        center_baseline(frame, FontKind::Ui, 11.5, ur),
                        &ms,
                        theme.warning,
                        clip,
                    );
                } else {
                    let msg = if u.commit_sha.is_empty() {
                        "已是最新，与上游内容一致".to_string()
                    } else {
                        format!("已是最新 · 上游最新提交 {} ({}) · {}", u.commit_sha, u.commit_date, u.commit_msg)
                    };
                    let ms = truncate_text(frame, FontKind::Ui, 11.5, &msg, ur.w);
                    frame.text(
                        FontKind::Ui,
                        11.5,
                        ur.x,
                        center_baseline(frame, FontKind::Ui, 11.5, ur),
                        &ms,
                        theme.sage,
                        clip,
                    );
                }
                dy += 34.0;
            }

            // Smart discovery candidates (if searched for this skill)
            if !discover_cands.is_empty() {
                frame.text(
                    FontKind::Ui,
                    11.0,
                    meta_r.x + 14.0,
                    dy + 12.0,
                    "智能溯源候选仓库（来自 skills.sh 公共索引）：",
                    theme.text_dim,
                    clip,
                );
                dy += 22.0;
                for cand in discover_cands.iter().take(4) {
                    let cr = Rect::new(meta_r.x + 14.0, dy, inner_w - 28.0, 28.0);
                    let bind_r = Rect::new(cr.right() - 50.0, cr.y + 2.0, 50.0, 22.0);
                    frame.rect_clipped(bind_r, theme.accent_fill, 5.5, clip);
                    let blw = frame.measure(FontKind::Ui, 11.0, "绑定");
                    frame.text(
                        FontKind::Ui,
                        11.0,
                        bind_r.x + (bind_r.w - blw) * 0.5,
                        center_baseline(frame, FontKind::Ui, 11.0, bind_r),
                        "绑定",
                        Color::hex(0xFFFFFF),
                        clip,
                    );
                    hits.push(HitRegion {
                        rect: bind_r.intersect(clip),
                        action: HitAction::BindOrigin {
                            skill_name: fam.name.clone(),
                            source: cand.source.clone(),
                        },
                        clickable: true,
                    });

                    let view_r = Rect::new(bind_r.x - 48.0, cr.y + 2.0, 42.0, 22.0);
                    draw_ghost_button(
                        frame,
                        view_r,
                        "查看",
                        cursor,
                        theme,
                        hits,
                        HitAction::OpenUrl(cand.url.clone()),
                    );

                    let inst_s = if cand.installs >= 1000 {
                        format!("{:.1}k 安装", cand.installs as f64 / 1000.0)
                    } else {
                        format!("{} 安装", cand.installs)
                    };
                    let label = format!("{}  ·  {}  ({})", cand.source, cand.skill_name, inst_s);
                    let ls = truncate_text(frame, FontKind::Mono, 11.0, &label, (view_r.x - 10.0 - cr.x).max(60.0));
                    frame.text(
                        FontKind::Mono,
                        11.0,
                        cr.x,
                        center_baseline(frame, FontKind::Mono, 11.0, cr),
                        &ls,
                        theme.text_muted,
                        clip,
                    );
                    dy += 30.0;
                }
            }
        }

        y += meta_box_h + 22.0;

        // 3. Paint `winc-typeset` full rich-text Markdown body!
        rich_hits = state
            .rich_md
            .draw(frame, viewport.x + px, y, clip, cursor, theme.accent, state.dark);
    });

    for rh in rich_hits {
        match rh {
            RichHit::Link { rect, url } => hits.push(HitRegion {
                rect,
                action: HitAction::OpenUrl(url),
                clickable: true,
            }),
            RichHit::CopyCode { rect, code } => hits.push(HitRegion {
                rect,
                action: HitAction::CopyCode(code),
                clickable: true,
            }),
        }
    }

    draw_scrollbar(
        frame,
        viewport,
        state.detail_scroll_y,
        state.detail_max_scroll,
        total_h,
        theme,
    );
}

fn draw_inline_editor(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    theme: Theme,
    viewport: Rect,
    px: f32,
    hits: &mut Vec<HitRegion>,
) {
    let hint_h = 30.0;
    let hint_r = Rect::new(viewport.x + px, viewport.y + 8.0, viewport.w - px * 2.0, hint_h);
    let hint_text = format!(
        "内联编辑 {}  ·  ⌘S 保存并备份快照  ·  ⌘V 粘贴  ·  Esc 退出",
        shorten_home(&state.editor.file_path)
    );
    frame.text(
        FontKind::Ui,
        11.0,
        hint_r.x,
        center_baseline(frame, FontKind::Ui, 11.0, hint_r),
        &hint_text,
        theme.text_dim,
        hint_r,
    );

    let ed_rect = Rect::new(
        viewport.x + px,
        viewport.y + hint_h + 10.0,
        (viewport.w - px * 2.0).max(120.0),
        (viewport.h - hint_h - 24.0).max(80.0),
    );
    frame.rect_clipped(ed_rect, theme.recessed, 8.0, viewport);
    frame.stroke(
        &rounded_outline(ed_rect.x, ed_rect.y, ed_rect.w, ed_rect.h, 8.0),
        1.0,
        theme.accent.alpha(0.45),
        viewport,
    );

    state.ensure_editor_line_states();
    let line_h = 20.0;
    let total_h = state.editor.lines.len() as f32 * line_h + 24.0;
    let max_scroll = (total_h - ed_rect.h).max(0.0);
    state.editor.scroll_y = state.editor.scroll_y.clamp(0.0, max_scroll);
    state.detail_max_scroll = max_scroll;
    state.detail_scroll_y = state.editor.scroll_y;

    let scroll_y = state.editor.scroll_y;
    let gutter_w = 40.0;
    let text_x = ed_rect.x + gutter_w + 8.0;
    let first_vis = ((scroll_y - 10.0) / line_h).floor().max(0.0) as usize;
    let last_vis = (((scroll_y + ed_rect.h) / line_h).ceil() as usize + 1).min(state.editor.lines.len());

    frame.within(ed_rect.inset(2.0, 2.0), |frame| {
        for idx in first_vis..last_vis {
            let line = &state.editor.lines[idx];
            let y = ed_rect.y + 10.0 + idx as f32 * line_h - scroll_y;
            let row_r = Rect::new(ed_rect.x + 2.0, y, ed_rect.w - 4.0, line_h);
            if idx == state.editor.row {
                frame.rect_clipped(row_r, theme.hover, 0.0, ed_rect);
            }
            let lnum = format!("{}", idx + 1);
            let nw = frame.measure(FontKind::Mono, 11.0, &lnum);
            let baseline = y + 14.5;
            frame.text(
                FontKind::Mono,
                11.0,
                ed_rect.x + gutter_w - 6.0 - nw,
                baseline,
                &lnum,
                theme.text_dim,
                ed_rect,
            );
            let syn_state = state
                .editor_line_states
                .get(idx)
                .copied()
                .unwrap_or_else(initial_md_state);
            let _ = draw_highlighted_md_line(
                frame,
                line,
                syn_state,
                text_x,
                baseline,
                12.0,
                state.dark,
                ed_rect,
            );

            // Draw crisp caret on active line
            if idx == state.editor.row {
                let prefix: String = line.chars().take(state.editor.col).collect();
                let cx = text_x + frame.measure(FontKind::Mono, 12.0, &prefix);
                frame.rect_clipped(
                    Rect::new(cx, y + 3.0, 1.5, line_h - 5.0),
                    theme.accent,
                    0.5,
                    ed_rect,
                );
            }

            hits.push(HitRegion {
                rect: row_r.intersect(ed_rect),
                action: HitAction::EditorClick {
                    row: idx,
                    col: line.chars().count(),
                },
                clickable: true,
            });
        }
    });

    draw_scrollbar(frame, ed_rect, state.editor.scroll_y, max_scroll, total_h, theme);
}

#[allow(clippy::too_many_arguments)]
fn draw_skill_sync_tab(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    fam: &SkillFamily,
    active_inst: &SkillItem,
    icons: &mut IconAtlas,
    theme: Theme,
    viewport: Rect,
    px: f32,
    hits: &mut Vec<HitRegion>,
) {
    state.ensure_sync_states_cached(&fam.name);
    let sync_states: Vec<(bool, bool)> = state
        .cached_sync_states
        .as_ref()
        .map(|(_, s)| s.clone())
        .unwrap_or_default();
    let inner_w = (viewport.w - px * 2.0).max(120.0);
    let scale = frame.scale();

    let is_project_view = active_inst.scope == ScopeKind::Project;

    // Check if THIS specific project has 2+ physical copies (e.g. .agents AND .claude)
    let same_project_dups: Vec<PathBuf> = if let Some(proj) = &active_inst.project_name {
        fam.instances
            .iter()
            .filter(|i| {
                i.scope == ScopeKind::Project
                    && i.project_name.as_deref() == Some(proj.as_str())
                    && !i.is_symlink
                    && i.real_dir != active_inst.real_dir
            })
            .map(|i| i.dir.clone())
            .collect()
    } else {
        Vec::new()
    };

    // Only show Global Drift banner when viewing a Global Harness skill with true global drift
    let show_global_drift_banner = !is_project_view && fam.status.is_true_drift();
    // Only show a gentle, non-forced hint when THIS project has duplicate subdirs inside the same repo
    let show_project_local_hint = is_project_view && !same_project_dups.is_empty();

    let banner_h = if show_global_drift_banner {
        60.0
    } else if show_project_local_hint {
        64.0
    } else {
        0.0
    };
    let switch_row_h = 48.0;
    let inst_row_h = 48.0;
    let diff_box_h = if state.diff_target_label.is_some() {
        36.0 + state.diff_lines.len().max(1) as f32 * 18.0 + 18.0
    } else {
        0.0
    };
    let total_h = 16.0
        + if banner_h > 0.0 { banner_h + 18.0 } else { 0.0 }
        + 24.0
        + fam.instances.len() as f32 * inst_row_h
        + if diff_box_h > 0.0 { 18.0 + diff_box_h } else { 0.0 }
        + 24.0
        + 24.0
        + SYNC_TARGETS.len() as f32 * switch_row_h
        + 24.0;

    state.detail_max_scroll = (total_h - viewport.h).max(0.0);
    state.detail_scroll_y = state.detail_scroll_y.clamp(0.0, state.detail_max_scroll);
    let scroll_y = state.detail_scroll_y;
    let cursor = state.cursor;

    frame.within(viewport.inset(1.0, 1.0), |frame| {
        let mut y = viewport.y + 16.0 - scroll_y;

        if show_global_drift_banner {
            let br = Rect::new(viewport.x + px, y, inner_w, banner_h);
            frame.rect_clipped(br, theme.recessed, 8.0, viewport);
            let global_phys = fam
                .instances
                .iter()
                .filter(|i| i.scope == ScopeKind::Global && !i.is_symlink)
                .count();
            let title = if fam.status == DriftStatus::Diverged {
                format!("全局客户端存在 {global_phys} 份内容不同的实体副本（全局漂移）")
            } else {
                format!("全局客户端存在 {global_phys} 份内容相同的重复副本")
            };
            frame.text(
                FontKind::Ui,
                12.5,
                br.x + 14.0,
                br.y + 24.0,
                &title,
                if fam.status == DriftStatus::Diverged {
                    theme.danger
                } else {
                    theme.warning
                },
                viewport,
            );
            frame.text(
                FontKind::Ui,
                11.0,
                br.x + 14.0,
                br.y + 44.0,
                "仅收敛全局客户端至 ~/.agents/skills，不会修改任何项目目录（旧副本进废纸篓）",
                theme.text_dim,
                viewport,
            );

            let btn_label = "收敛到 ~/.agents";
            let bw = frame.measure(FontKind::Ui, 12.0, btn_label) + 22.0;
            let btn_r = Rect::new(br.right() - 14.0 - bw, br.y + (br.h - 28.0) * 0.5, bw, 28.0);
            frame.rect_clipped(
                btn_r,
                if btn_r.contains(cursor.0, cursor.1) {
                    theme.accent_fill.alpha(0.88)
                } else {
                    theme.accent_fill
                },
                6.5,
                viewport,
            );
            let lw = frame.measure(FontKind::Ui, 12.0, btn_label);
            frame.text(
                FontKind::Ui,
                12.0,
                btn_r.x + (btn_r.w - lw) * 0.5,
                center_baseline(frame, FontKind::Ui, 12.0, btn_r),
                btn_label,
                Color::hex(0xFFFFFF),
                viewport,
            );
            hits.push(HitRegion {
                rect: btn_r.intersect(viewport),
                action: HitAction::ConvergeSkill(fam.name.clone()),
                clickable: true,
            });
            y += banner_h + 18.0;
        } else if show_project_local_hint {
            let br = Rect::new(viewport.x + px, y, inner_w, banner_h);
            frame.rect_clipped(br, theme.recessed, 8.0, viewport);
            let btn_label = "转为仓内相对软链";
            let bw = frame.measure(FontKind::Ui, 11.5, btn_label) + 18.0;
            let btn_r = Rect::new(br.right() - 14.0 - bw, br.y + (br.h - 26.0) * 0.5, bw, 26.0);
            let text_max = (btn_r.x - 14.0 - (br.x + 14.0)).max(120.0);

            let title = "轻量提示：本项目内多个子目录均存有实体副本（非强制）";
            let ts = truncate_text(frame, FontKind::Ui, 12.0, title, text_max);
            frame.text(FontKind::Ui, 12.0, br.x + 14.0, br.y + 24.0, &ts, theme.text, viewport);

            let sub = "可保留独立实体；如希望项目内只改一份，可转为仓内相对软链（Git 拉取完全可用）";
            let ss = truncate_text(frame, FontKind::Ui, 11.0, sub, text_max);
            frame.text(FontKind::Ui, 11.0, br.x + 14.0, br.y + 45.0, &ss, theme.text_dim, viewport);

            draw_ghost_button(
                frame,
                btn_r,
                btn_label,
                cursor,
                theme,
                hits,
                HitAction::LinkWithinProject {
                    skill_name: fam.name.clone(),
                    canonical_dir: active_inst.dir.clone(),
                    dup_dirs: same_project_dups.clone(),
                },
            );
            y += banner_h + 18.0;
        }

        // Section 1: All Disk Instances
        frame.text(
            FontKind::Ui,
            11.5,
            viewport.x + px + 2.0,
            y + 14.0,
            &format!("所在位置（{}）", fam.instances.len()),
            theme.text_dim,
            viewport,
        );
        y += 24.0;

        let inst_h = fam.instances.len() as f32 * inst_row_h;
        let inst_r = Rect::new(viewport.x + px, y, inner_w, inst_h);
        frame.rect_clipped(inst_r, theme.recessed, 8.0, viewport);

        for (i, inst) in fam.instances.iter().enumerate() {
            let ry = y + i as f32 * inst_row_h;
            let rr = Rect::new(viewport.x + px, ry, inner_w, inst_row_h);
            if i + 1 < fam.instances.len() {
                frame.rect_clipped(
                    Rect::new(rr.x + 14.0, rr.bottom() - 1.0, rr.w - 28.0, 1.0),
                    theme.separator,
                    0.0,
                    viewport,
                );
            }

            let scope_label = match (&inst.project_name, inst.scope) {
                (Some(p), ScopeKind::Project) => p.clone(),
                _ => inst.display_source.clone(),
            };
            let is_active = inst.dir == active_inst.dir;
            let same_hash = inst.meta.content_hash == active_inst.meta.content_hash;
            let kind_tag = if inst.external_git_symlink {
                ("Git 外链风险", theme.danger)
            } else if is_active {
                ("当前", theme.accent)
            } else if inst.is_symlink {
                ("软链", theme.sage)
            } else if !is_project_view && inst.scope == ScopeKind::Global && fam.status.is_true_drift() {
                if !same_hash {
                    ("全局分叉", theme.danger)
                } else {
                    ("全局重复", theme.warning)
                }
            } else if !same_hash {
                ("内容不同", theme.text_muted)
            } else {
                ("一致", theme.text_dim)
            };

            let reveal_r = Rect::new(rr.right() - 62.0, rr.y + (inst_row_h - 24.0) * 0.5, 50.0, 24.0);
            draw_ghost_button(
                frame,
                reveal_r,
                "Finder",
                cursor,
                theme,
                hits,
                HitAction::RevealPath(inst.dir.clone()),
            );

            let mut right_edge = reveal_r.x;
            if inst.external_git_symlink {
                let mat_w = 56.0;
                let mat_r = Rect::new(right_edge - mat_w - 4.0, rr.y + (inst_row_h - 24.0) * 0.5, mat_w, 24.0);
                frame.rect_clipped(
                    mat_r,
                    if mat_r.contains(cursor.0, cursor.1) {
                        theme.danger_fill.alpha(0.88)
                    } else {
                        theme.danger_fill
                    },
                    6.0,
                    viewport,
                );
                let mlw = frame.measure(FontKind::Ui, 11.5, "实体化");
                frame.text(
                    FontKind::Ui,
                    11.5,
                    mat_r.x + (mat_r.w - mlw) * 0.5,
                    center_baseline(frame, FontKind::Ui, 11.5, mat_r),
                    "实体化",
                    Color::hex(0xFFFFFF),
                    viewport,
                );
                hits.push(HitRegion {
                    rect: mat_r.intersect(viewport),
                    action: HitAction::MaterializeSkill {
                        skill_name: fam.name.clone(),
                        link_dir: inst.dir.clone(),
                    },
                    clickable: true,
                });
                right_edge = mat_r.x;
            } else if !is_active && !inst.is_symlink {
                let sync_w = 46.0;
                let sync_r = Rect::new(right_edge - sync_w - 4.0, rr.y + (inst_row_h - 24.0) * 0.5, sync_w, 24.0);
                draw_ghost_button(
                    frame,
                    sync_r,
                    "同步",
                    cursor,
                    theme,
                    hits,
                    HitAction::MirrorSyncSkill {
                        skill_name: fam.name.clone(),
                        src_dir: active_inst.real_dir.clone(),
                        dst_dir: inst.dir.clone(),
                    },
                );
                right_edge = sync_r.x;

                if !same_hash {
                    let cmp_r = Rect::new(right_edge - 48.0, rr.y + (inst_row_h - 24.0) * 0.5, 44.0, 24.0);
                    draw_ghost_button(
                        frame,
                        cmp_r,
                        "对比",
                        cursor,
                        theme,
                        hits,
                        HitAction::CompareDiverged {
                            label: scope_label.clone(),
                            path: inst.skill_md_path.clone(),
                        },
                    );
                    right_edge = cmp_r.x;
                }
            }

            let tag_w = frame.measure(FontKind::Ui, 11.0, kind_tag.0);
            let max_w = (right_edge - 12.0 - (rr.x + 14.0)).max(60.0);
            let scope_max = (max_w - tag_w - 10.0).max(40.0);
            let scope_s = truncate_text(frame, FontKind::Ui, 12.5, &scope_label, scope_max);
            let after = frame.text(
                FontKind::Ui,
                12.5,
                rr.x + 14.0,
                rr.y + 20.0,
                &scope_s,
                theme.text,
                viewport,
            );
            frame.text(
                FontKind::Ui,
                11.0,
                after + 8.0,
                rr.y + 19.5,
                kind_tag.0,
                kind_tag.1,
                viewport,
            );
            let path_s = truncate_text(frame, FontKind::Mono, 11.0, &shorten_home(&inst.dir), max_w);
            frame.text(FontKind::Mono, 11.0, rr.x + 14.0, rr.y + 38.0, &path_s, theme.text_dim, viewport);
        }

        // Inline Unified Diff Viewer when comparing a diverged / different-project copy
        if let Some(diff_label) = &state.diff_target_label {
            y += inst_h + 18.0;
            let dr = Rect::new(viewport.x + px, y, inner_w, diff_box_h);
            frame.rect_clipped(dr, theme.recessed, 8.0, viewport);
            let close_r = Rect::new(dr.right() - 56.0, dr.y + 6.0, 44.0, 22.0);
            draw_ghost_button(frame, close_r, "收起", cursor, theme, hits, HitAction::CloseDiff);
            let hdr = format!("差异对比：当前 vs {diff_label}");
            let hs = truncate_text(frame, FontKind::Ui, 11.5, &hdr, (close_r.x - 12.0 - (dr.x + 14.0)).max(60.0));
            frame.text(FontKind::Ui, 11.5, dr.x + 14.0, dr.y + 21.0, &hs, theme.text_muted, viewport);

            let mut ly = dr.y + 42.0;
            if state.diff_lines.is_empty() {
                frame.text(FontKind::Ui, 11.5, dr.x + 14.0, ly, "两份文件内容一致", theme.sage, viewport);
            } else {
                for (sign, text) in &state.diff_lines {
                    if ly >= viewport.y - 20.0 && ly <= viewport.bottom() + 20.0 {
                        let (row_tint, fg) = match sign {
                            '-' => (theme.danger.alpha(0.10), theme.danger),
                            '+' => (theme.sage.alpha(0.11), theme.sage),
                            _ => (Color::hex(0x000000).alpha(0.0), theme.text_dim),
                        };
                        if row_tint.a > 0.0 {
                            frame.rect_clipped(
                                Rect::new(dr.x + 8.0, ly - 13.0, dr.w - 16.0, 17.5),
                                row_tint,
                                3.0,
                                viewport,
                            );
                        }
                        let line_s = truncate_text(
                            frame,
                            FontKind::Mono,
                            11.0,
                            &format!("{sign} {text}"),
                            dr.w - 28.0,
                        );
                        frame.text(FontKind::Mono, 11.0, dr.x + 14.0, ly, &line_s, fg, viewport);
                    }
                    ly += 18.0;
                }
            }
            y += diff_box_h + 22.0;
        } else {
            y += inst_h + 22.0;
        }

        // Section 2: Global Harness Distribution Matrix
        let matrix_title = "同步到全局客户端";
        frame.text(
            FontKind::Ui,
            11.5,
            viewport.x + px + 2.0,
            y + 14.0,
            matrix_title,
            theme.text_dim,
            viewport,
        );
        y += 24.0;

        let mat_h = SYNC_TARGETS.len() as f32 * switch_row_h;
        let mat_r = Rect::new(viewport.x + px, y, inner_w, mat_h);
        frame.rect_clipped(mat_r, theme.recessed, 8.0, viewport);

        for (i, target) in SYNC_TARGETS.iter().enumerate() {
            let ry = y + i as f32 * switch_row_h;
            let rr = Rect::new(viewport.x + px, ry, inner_w, switch_row_h);
            if i + 1 < SYNC_TARGETS.len() {
                frame.rect_clipped(
                    Rect::new(rr.x + 48.0, rr.bottom() - 1.0, rr.w - 60.0, 1.0),
                    theme.separator,
                    0.0,
                    viewport,
                );
            }
            if viewport.contains(cursor.0, cursor.1) && rr.contains(cursor.0, cursor.1) {
                frame.rect_clipped(rr, theme.hover, 0.0, viewport);
            }

            draw_square_icon(
                frame,
                icons,
                target.id,
                rr.x + 12.0,
                rr.y + (switch_row_h - 22.0) * 0.5,
                22.0,
                scale,
                viewport,
            );

            let (present, is_sym) = sync_states.get(i).copied().unwrap_or((false, false));
            let switch_r = Rect::new(rr.right() - 46.0, rr.y + (switch_row_h - 20.0) * 0.5, 34.0, 20.0);
            draw_switch(frame, switch_r, present, theme, viewport);

            let mode_text = if present {
                if is_sym {
                    "已软链"
                } else {
                    "实体源"
                }
            } else {
                "未同步"
            };
            let mw = frame.measure(FontKind::Ui, 11.0, mode_text);
            frame.text(
                FontKind::Ui,
                11.0,
                switch_r.x - 12.0 - mw,
                center_baseline(frame, FontKind::Ui, 11.0, rr),
                mode_text,
                if present { theme.sage } else { theme.text_dim },
                viewport,
            );

            let tx = rr.x + 46.0;
            let max_w = (switch_r.x - 12.0 - mw - 14.0 - tx).max(60.0);
            frame.text(FontKind::Ui, 12.5, tx, rr.y + 20.5, target.name, theme.text, viewport);
            let note_s = truncate_text(frame, FontKind::Mono, 11.0, target.note, max_w);
            frame.text(FontKind::Mono, 11.0, tx, rr.y + 37.5, &note_s, theme.text_dim, viewport);

            hits.push(HitRegion {
                rect: rr.intersect(viewport),
                action: HitAction::ToggleHarnessSync {
                    skill_name: fam.name.clone(),
                    target_id: target.id.to_string(),
                },
                clickable: true,
            });
        }
    });

    draw_scrollbar(
        frame,
        viewport,
        state.detail_scroll_y,
        state.detail_max_scroll,
        total_h,
        theme,
    );
}

fn draw_skill_versions_tab(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    fam: &SkillFamily,
    theme: Theme,
    viewport: Rect,
    px: f32,
    hits: &mut Vec<HitRegion>,
) {
    let inner_w = (viewport.w - px * 2.0).max(120.0);
    let cursor = state.cursor;
    if state.versions_loading {
        draw_empty(frame, viewport, "正在异步读取 Git 提交与本地快照…", theme);
        return;
    }
    let versions = &state.cached_versions;
    let selected_vid = state.selected_version_id.as_deref();

    let selected_preview_lines: Vec<&str> = selected_vid
        .and_then(|id| versions.iter().find(|v| v.id == id))
        .map(|v| v.content.lines().take(40).collect())
        .unwrap_or_default();

    let vrow_h = 46.0;
    let preview_h = if selected_preview_lines.is_empty() {
        0.0
    } else {
        28.0 + selected_preview_lines.len() as f32 * 17.5 + 16.0
    };
    let total_h = 54.0 + versions.len().max(1) as f32 * vrow_h + 20.0 + preview_h + 24.0;
    state.detail_max_scroll = (total_h - viewport.h).max(0.0);
    state.detail_scroll_y = state.detail_scroll_y.clamp(0.0, state.detail_max_scroll);
    let scroll_y = state.detail_scroll_y;

    frame.within(viewport.inset(1.0, 1.0), |frame| {
        let mut y = viewport.y + 14.0 - scroll_y;

        // Top action row
        frame.text(
            FontKind::Ui,
            11.5,
            viewport.x + px,
            y + 18.0,
            "自动读取 Git 提交记录与本地快照（编辑或收敛前自动留存备份）",
            theme.text_dim,
            viewport,
        );
        let snap_w = 82.0;
        let snap_r = Rect::new(viewport.x + px + inner_w - snap_w, y + 2.0, snap_w, 26.0);
        draw_ghost_button(
            frame,
            snap_r,
            "+ 创建快照",
            cursor,
            theme,
            hits,
            HitAction::CreateSnapshot(fam.name.clone()),
        );
        y += 38.0;

        if versions.is_empty() {
            let empty_r = Rect::new(viewport.x + px, y, inner_w, 56.0);
            frame.rect_clipped(empty_r, theme.recessed, 8.0, viewport);
            frame.text(
                FontKind::Ui,
                12.0,
                empty_r.x + 16.0,
                center_baseline(frame, FontKind::Ui, 12.0, empty_r),
                "暂无历史快照或 Git 记录。点击右上角「+ 创建快照」或编辑保存后将自动生成。",
                theme.text_dim,
                viewport,
            );
            return;
        }

        let list_h = versions.len() as f32 * vrow_h;
        frame.rect_clipped(
            Rect::new(viewport.x + px, y, inner_w, list_h),
            theme.recessed,
            8.0,
            viewport,
        );

        for (i, v) in versions.iter().enumerate() {
            let ry = y + i as f32 * vrow_h;
            let rr = Rect::new(viewport.x + px, ry, inner_w, vrow_h);
            let is_sel = selected_vid == Some(v.id.as_str());
            if is_sel {
                frame.rect_clipped(rr, theme.nav_active, 0.0, viewport);
            } else if viewport.contains(cursor.0, cursor.1) && rr.contains(cursor.0, cursor.1) {
                frame.rect_clipped(rr, theme.hover, 0.0, viewport);
            }
            if i + 1 < versions.len() {
                frame.rect_clipped(
                    Rect::new(rr.x + 14.0, rr.bottom() - 1.0, rr.w - 28.0, 1.0),
                    theme.separator,
                    0.0,
                    viewport,
                );
            }

            let restore_r = Rect::new(rr.right() - 62.0, rr.y + (vrow_h - 24.0) * 0.5, 50.0, 24.0);
            draw_ghost_button(
                frame,
                restore_r,
                "回滚",
                cursor,
                theme,
                hits,
                HitAction::RestoreVersion {
                    skill_name: fam.name.clone(),
                    version_id: v.id.clone(),
                },
            );

            let tw = frame.measure(FontKind::Mono, 11.0, &v.timestamp);
            frame.text(
                FontKind::Mono,
                11.0,
                restore_r.x - 12.0 - tw,
                center_baseline(frame, FontKind::Mono, 11.0, rr),
                &v.timestamp,
                theme.text_dim,
                viewport,
            );

            let after = frame.text(FontKind::Ui, 12.5, rr.x + 14.0, rr.y + 19.5, &v.summary, theme.text, viewport);
            frame.text(
                FontKind::Mono,
                11.0,
                after + 8.0,
                rr.y + 19.0,
                &format!("{} · {}", v.source, v.label),
                if v.source == "Git" {
                    theme.accent
                } else {
                    theme.sage
                },
                viewport,
            );
            let lines_info = format!("{} 行", v.content.lines().count());
            frame.text(FontKind::Mono, 11.0, rr.x + 14.0, rr.y + 36.5, &lines_info, theme.text_dim, viewport);

            hits.push(HitRegion {
                rect: Rect::new(rr.x, rr.y, (restore_r.x - rr.x - 4.0).max(40.0), rr.h).intersect(viewport),
                action: HitAction::SelectVersion(v.id.clone()),
                clickable: true,
            });
        }

        y += list_h + 18.0;

        if !selected_preview_lines.is_empty() {
            let pr = Rect::new(viewport.x + px, y, inner_w, preview_h);
            frame.rect_clipped(pr, theme.recessed, 8.0, viewport);
            frame.text(
                FontKind::Ui,
                11.0,
                pr.x + 14.0,
                pr.y + 18.0,
                "选中版本内容预览（前 40 行）",
                theme.text_dim,
                viewport,
            );
            let mut ly = pr.y + 38.0;
            for line in &selected_preview_lines {
                if ly >= viewport.y - 20.0 && ly <= viewport.bottom() + 20.0 {
                    let s = truncate_text(frame, FontKind::Mono, 11.0, line, inner_w - 28.0);
                    frame.text(FontKind::Mono, 11.0, pr.x + 14.0, ly, &s, theme.text_muted, viewport);
                }
                ly += 17.5;
            }
        }
    });

    draw_scrollbar(
        frame,
        viewport,
        state.detail_scroll_y,
        state.detail_max_scroll,
        total_h,
        theme,
    );
}

// ============================================================================
// PAGE 2: MCP HUB (MASTER-DETAIL)
// ============================================================================

fn draw_mcp_hub(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    area: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let top_r = Rect::new(area.x, area.y, area.w, TOP_BAR_H);
    let title_box = Rect::new(area.x + PAD_X, area.y + 15.0, 260.0, 30.0);
    frame.text(
        FontKind::Ui,
        16.0,
        title_box.x,
        center_baseline(frame, FontKind::Ui, 16.0, title_box),
        "MCP 中心",
        theme.text,
        top_r,
    );

    if let Some(r) = &state.report {
        let info = format!(
            "{} 个服务 · {} 处配置",
            r.mcp_families.len(),
            r.mcps.iter().filter(|m| !m.cleaned).count()
                + r.project_mcps.iter().filter(|m| !m.cleaned).count()
        );
        let iw = frame.measure(FontKind::Mono, 11.5, &info);
        frame.text(
            FontKind::Mono,
            11.5,
            area.right() - PAD_X - iw,
            center_baseline(frame, FontKind::Mono, 11.5, title_box),
            &info,
            theme.text_dim,
            top_r,
        );
    }

    let body = Rect::new(
        area.x + PAD_X,
        area.y + TOP_BAR_H + 4.0,
        (area.w - PAD_X * 2.0).max(200.0),
        (area.h - TOP_BAR_H - 22.0).max(120.0),
    );

    let Some(report) = state.report.clone() else {
        draw_empty(frame, body, "正在扫描 MCP 配置…", theme);
        return;
    };
    if report.mcp_families.is_empty() {
        draw_empty(frame, body, "未在本地 AI 客户端或项目中发现 MCP 配置", theme);
        return;
    }

    let master_w = (body.w * 0.34).clamp(250.0, 320.0);
    let gap = 16.0;
    let master_rect = Rect::new(body.x, body.y, master_w, body.h);
    let detail_rect = Rect::new(
        master_rect.right() + gap,
        body.y,
        (body.w - master_w - gap).max(240.0),
        body.h,
    );
    state.master_viewport = master_rect;
    state.detail_viewport = detail_rect;

    // Master list
    frame.rounded(master_rect, theme.group, GROUP_RADIUS);
    frame.stroke(
        &rounded_outline(
            master_rect.x,
            master_rect.y,
            master_rect.w,
            master_rect.h,
            GROUP_RADIUS,
        ),
        1.0,
        theme.group_edge,
        master_rect,
    );

    let families = &report.mcp_families;
    let row_h = 54.0;
    let total_h = families.len() as f32 * row_h;
    state.master_max_scroll = (total_h - master_rect.h).max(0.0);
    state.master_scroll_y = state.master_scroll_y.clamp(0.0, state.master_max_scroll);
    let scroll_y = state.master_scroll_y;
    let cursor = state.cursor;
    let sel_name = state.selected_mcp_name.as_deref();

    frame.within(master_rect.inset(1.0, 1.0), |frame| {
        for (i, fam) in families.iter().enumerate() {
            let y = master_rect.y + i as f32 * row_h - scroll_y;
            if y + row_h < master_rect.y || y > master_rect.bottom() {
                continue;
            }
            let r = Rect::new(master_rect.x, y, master_rect.w, row_h);
            let selected = sel_name == Some(fam.server_name.as_str());
            if selected {
                frame.rect_clipped(r, theme.nav_active, 0.0, master_rect);
                frame.rect_clipped(
                    Rect::new(r.x + 1.0, r.y + 10.0, 2.5, r.h - 20.0),
                    theme.accent,
                    1.2,
                    master_rect,
                );
            } else if master_rect.contains(cursor.0, cursor.1) && r.contains(cursor.0, cursor.1) {
                frame.rect_clipped(r, theme.hover, 0.0, master_rect);
            }
            if i + 1 < families.len() {
                frame.rect_clipped(
                    Rect::new(r.x + 16.0, r.bottom() - 1.0, r.w - 28.0, 1.0),
                    theme.separator,
                    0.0,
                    master_rect,
                );
            }

            let right_s = if fam.has_drift {
                "漂移".to_string()
            } else {
                fam.transport.clone()
            };
            let rw = frame.measure(FontKind::Mono, 11.0, &right_s);
            frame.text(
                FontKind::Mono,
                11.0,
                r.right() - 12.0 - rw,
                r.y + 23.0,
                &right_s,
                if fam.has_drift {
                    theme.warning
                } else {
                    theme.text_dim
                },
                master_rect,
            );

            let max_w = (r.right() - rw - 24.0 - (r.x + 16.0)).max(50.0);
            let name_s = truncate_text(frame, FontKind::Ui, 13.0, &fam.server_name, max_w);
            frame.text(FontKind::Ui, 13.0, r.x + 16.0, r.y + 23.0, &name_s, theme.text, master_rect);

            let clients: Vec<String> = fam
                .instances
                .iter()
                .map(|m| {
                    m.project_name
                        .clone()
                        .unwrap_or_else(|| m.harness_name.clone())
                })
                .collect();
            let sub_s = truncate_text(
                frame,
                FontKind::Ui,
                11.0,
                &clients.join(" · "),
                r.w - 30.0,
            );
            frame.text(
                FontKind::Ui,
                11.0,
                r.x + 16.0,
                r.y + 41.0,
                &sub_s,
                theme.text_dim,
                master_rect,
            );

            hits.push(HitRegion {
                rect: r.intersect(master_rect),
                action: HitAction::SelectMcp(fam.server_name.clone()),
                clickable: true,
            });
        }
    });
    draw_scrollbar(frame, master_rect, state.master_scroll_y, state.master_max_scroll, total_h, theme);

    // Detail pane
    frame.rounded(detail_rect, theme.group, GROUP_RADIUS);
    frame.stroke(
        &rounded_outline(
            detail_rect.x,
            detail_rect.y,
            detail_rect.w,
            detail_rect.h,
            GROUP_RADIUS,
        ),
        1.0,
        theme.group_edge,
        detail_rect,
    );

    let Some(fam) = state
        .selected_mcp_name
        .as_deref()
        .and_then(|n| report.mcp_families.iter().find(|m| m.server_name == n))
    else {
        draw_empty(frame, detail_rect, "选择一个 MCP 服务查看配置分布", theme);
        return;
    };

    let px = 20.0;
    let inner_w = (detail_rect.w - px * 2.0).max(120.0);
    let scale = frame.scale();
    let mut y = detail_rect.y + 28.0;

    frame.text(
        FontKind::Ui,
        16.0,
        detail_rect.x + px,
        y,
        &fam.server_name,
        theme.text,
        detail_rect,
    );
    let sub = fam.drift_note.as_deref().unwrap_or(if fam.command_or_url.is_empty() {
        "安全显示：已自动屏蔽环境变量与 API 密钥"
    } else {
        &fam.command_or_url
    });
    let sub_s = truncate_text(frame, FontKind::Mono, 11.5, sub, inner_w);
    frame.text(
        FontKind::Mono,
        11.5,
        detail_rect.x + px,
        y + 20.0,
        &sub_s,
        if fam.has_drift {
            theme.warning
        } else {
            theme.text_dim
        },
        detail_rect,
    );
    y += 42.0;

    frame.rect(
        Rect::new(detail_rect.x + 1.0, y, detail_rect.w - 2.0, 1.0),
        theme.separator,
    );

    let mcp_body = Rect::new(
        detail_rect.x,
        y + 1.0,
        detail_rect.w,
        (detail_rect.bottom() - (y + 1.0)).max(40.0),
    );
    state.detail_viewport = mcp_body;

    let irow_h = 52.0;
    let ih = fam.instances.len() as f32 * irow_h;
    let json_src = fam
        .instances
        .iter()
        .find(|m| {
            m.config_file
                .extension()
                .map(|e| e.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
        })
        .cloned();
    let total_mcp_h = 18.0 + 22.0 + ih + if json_src.is_some() { 82.0 } else { 20.0 };
    state.detail_max_scroll = (total_mcp_h - mcp_body.h).max(0.0);
    state.detail_scroll_y = state.detail_scroll_y.clamp(0.0, state.detail_max_scroll);
    let dscroll = state.detail_scroll_y;

    frame.within(mcp_body.inset(1.0, 1.0), |frame| {
        let mut y = mcp_body.y + 18.0 - dscroll;

        // Instances section
        frame.text(
            FontKind::Ui,
            11.5,
            detail_rect.x + px,
            y + 12.0,
            &format!("已配置的客户端与项目（{}）", fam.instances.len()),
            theme.text_dim,
            mcp_body,
        );
        y += 22.0;

        frame.rect_clipped(
            Rect::new(detail_rect.x + px, y, inner_w, ih),
            theme.recessed,
            8.0,
            mcp_body,
        );

        for (i, inst) in fam.instances.iter().enumerate() {
            let rr = Rect::new(detail_rect.x + px, y + i as f32 * irow_h, inner_w, irow_h);
            if rr.bottom() < mcp_body.y || rr.y > mcp_body.bottom() {
                continue;
            }
            if i + 1 < fam.instances.len() {
                frame.rect_clipped(
                    Rect::new(rr.x + 48.0, rr.bottom() - 1.0, rr.w - 60.0, 1.0),
                    theme.separator,
                    0.0,
                    mcp_body,
                );
            }
            draw_square_icon(
                frame,
                icons,
                &inst.icon_id,
                rr.x + 12.0,
                rr.y + (irow_h - 24.0) * 0.5,
                24.0,
                scale,
                mcp_body,
            );

            let rm_r = Rect::new(rr.right() - 56.0, rr.y + (irow_h - 24.0) * 0.5, 44.0, 24.0);
            draw_ghost_button(
                frame,
                rm_r,
                "移除",
                cursor,
                theme,
                hits,
                HitAction::RemoveMcp(inst.id.clone()),
            );

            let cfg_r = Rect::new(rm_r.x - 56.0, rr.y + (irow_h - 24.0) * 0.5, 50.0, 24.0);
            draw_ghost_button(
                frame,
                cfg_r,
                "配置",
                cursor,
                theme,
                hits,
                HitAction::RevealPath(inst.config_file.clone()),
            );

            let title = match &inst.project_name {
                Some(p) => format!("{p} · {}", inst.harness_name),
                None => inst.harness_name.clone(),
            };
            let tx = rr.x + 46.0;
            let mw = (cfg_r.x - 10.0 - tx).max(60.0);
            let title_s = truncate_text(frame, FontKind::Ui, 12.5, &title, mw * 0.72);
            let after = frame.text(
                FontKind::Ui,
                12.5,
                tx,
                rr.y + 21.5,
                &title_s,
                theme.text,
                mcp_body,
            );
            if inst.disabled {
                frame.text(FontKind::Ui, 11.0, after + 8.0, rr.y + 21.0, "已停用", theme.text_dim, mcp_body);
            }
            let sub = format!("{} · {}", inst.transport, shorten_home(&inst.config_file));
            let sub_s = truncate_text(frame, FontKind::Mono, 11.0, &sub, mw);
            frame.text(
                FontKind::Mono,
                11.0,
                tx,
                rr.y + 39.0,
                &sub_s,
                theme.text_dim,
                mcp_body,
            );
        }

        y += ih + 22.0;

        // Quick cross-client JSON sync buttons (if source is a JSON config)
        if let Some(json_src) = &json_src {
            frame.text(
                FontKind::Ui,
                11.5,
                detail_rect.x + px,
                y + 12.0,
                "一键同步此 MCP 到其他 JSON 客户端",
                theme.text_dim,
                mcp_body,
            );
            y += 24.0;
            let home = crate::skills_ops::home_dir();
            let targets = [
                ("Cursor", home.join(".cursor/mcp.json")),
                ("Claude Code", home.join(".claude.json")),
                ("Antigravity", home.join(".gemini/antigravity/mcp_config.json")),
                ("OpenCode", home.join(".config/opencode/opencode.json")),
            ];
            let mut bx = detail_rect.x + px;
            for (label, dest) in targets {
                let already = fam.instances.iter().any(|m| m.config_file == dest);
                if already {
                    continue;
                }
                let text = format!("+ {label}");
                let bw = frame.measure(FontKind::Ui, 12.0, &text) + 20.0;
                let br = Rect::new(bx, y, bw, 28.0);
                frame.rect_clipped(
                    br,
                    if br.contains(cursor.0, cursor.1) {
                        theme.nav_active
                    } else {
                        theme.recessed
                    },
                    7.0,
                    mcp_body,
                );
                frame.text(
                    FontKind::Ui,
                    12.0,
                    br.x + 10.0,
                    center_baseline(frame, FontKind::Ui, 12.0, br),
                    &text,
                    theme.text_muted,
                    mcp_body,
                );
                hits.push(HitRegion {
                    rect: br.intersect(mcp_body),
                    action: HitAction::SyncMcp {
                        server_name: fam.server_name.clone(),
                        src: json_src.config_file.clone(),
                        dest,
                    },
                    clickable: true,
                });
                bx += bw + 8.0;
            }
        }
    });

    draw_scrollbar(frame, mcp_body, state.detail_scroll_y, state.detail_max_scroll, total_mcp_h, theme);
}

// ============================================================================
// PAGE 3: DRIFT RADAR & EDUCATIONAL GUIDE
// ============================================================================

fn draw_guide_page(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    theme: Theme,
    area: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let top_r = Rect::new(area.x, area.y, area.w, TOP_BAR_H);
    let title_box = Rect::new(area.x + PAD_X, area.y + 15.0, 320.0, 30.0);
    frame.text(
        FontKind::Ui,
        16.0,
        title_box.x,
        center_baseline(frame, FontKind::Ui, 16.0, title_box),
        "漂移诊断与标准指南",
        theme.text,
        top_r,
    );

    let viewport = Rect::new(
        area.x,
        area.y + TOP_BAR_H,
        area.w,
        (area.h - TOP_BAR_H).max(120.0),
    );
    state.page_viewport = viewport;

    let Some(report) = state.report.clone() else {
        draw_empty(frame, viewport, "正在生成诊断报告…", theme);
        return;
    };

    let content_x = viewport.x + PAD_X;
    let content_w = (viewport.w - PAD_X * 2.0).max(200.0);
    let cursor = state.cursor;

    let drift_skills: Vec<&SkillFamily> = report
        .skill_families
        .iter()
        .filter(|f| f.status.is_true_drift() || f.instances.iter().any(|i| i.external_git_symlink))
        .collect();
    let dup_count = drift_skills
        .iter()
        .filter(|f| f.status == DriftStatus::Duplicate)
        .count();

    let metrics_h = 74.0;
    let drift_list_h = if drift_skills.is_empty() {
        48.0
    } else {
        drift_skills.len().min(8) as f32 * 48.0
    };
    let guide_card_1_h = 150.0;
    let guide_card_proj_h = 176.0;
    let guide_card_2_h = 266.0;
    let total_h = 8.0
        + metrics_h
        + 22.0
        + 24.0
        + drift_list_h
        + 24.0
        + 24.0
        + guide_card_1_h
        + 16.0
        + guide_card_proj_h
        + 16.0
        + guide_card_2_h
        + 28.0;

    state.page_max_scroll = (total_h - viewport.h).max(0.0);
    state.page_scroll_y = state.page_scroll_y.clamp(0.0, state.page_max_scroll);
    let scroll_y = state.page_scroll_y;

    frame.within(viewport, |frame| {
        let mut y = viewport.y + 8.0 - scroll_y;

        // 1. 4-Column Health Summary Strip
        let mr = Rect::new(content_x, y, content_w, metrics_h);
        frame.rect_clipped(mr, theme.group, GROUP_RADIUS, viewport);
        frame.stroke(
            &rounded_outline(mr.x, mr.y, mr.w, mr.h, GROUP_RADIUS),
            1.0,
            theme.group_edge,
            viewport,
        );
        let col_w = mr.w / 4.0;
        let local_dup_count = report
            .skill_families
            .iter()
            .filter(|f| matches!(f.status, DriftStatus::ProjectLocalDup { .. }))
            .count();
        let stats = [
            ("目录 / 容器", report.skill_containers.len().to_string(), theme.text),
            (
                "全局 Harness 漂移",
                report.drift_issue_count.to_string(),
                if report.drift_issue_count > 0 {
                    theme.warning
                } else {
                    theme.sage
                },
            ),
            ("项目内可合并", local_dup_count.to_string(), theme.text_muted),
            (
                "全局 L1 上下文",
                format!("~{} t", report.global_l1_tokens),
                theme.text,
            ),
        ];
        for (i, (label, val, col)) in stats.into_iter().enumerate() {
            let cx = mr.x + i as f32 * col_w;
            if i > 0 {
                frame.rect_clipped(
                    Rect::new(cx, mr.y + 16.0, 1.0, mr.h - 32.0),
                    theme.separator,
                    0.0,
                    viewport,
                );
            }
            frame.text(FontKind::Ui, 11.5, cx + 18.0, mr.y + 26.0, label, theme.text_dim, viewport);
            frame.text(FontKind::Mono, 18.0, cx + 18.0, mr.y + 54.0, &val, col, viewport);
        }
        y += metrics_h + 22.0;

        // 2. Drift Radar Checklist
        frame.text(
            FontKind::Ui,
            11.5,
            content_x + 4.0,
            y + 14.0,
            "全局客户端漂移体检（项目仓库保持独立自包含，不纳入全局漂移告警）",
            theme.text_dim,
            viewport,
        );
        if dup_count > 0 {
            let bl = format!("一键收敛 {dup_count} 个重复副本");
            let bw = frame.measure(FontKind::Ui, 11.5, &bl) + 18.0;
            let br = Rect::new(content_x + content_w - bw, y - 2.0, bw, 24.0);
            frame.rect_clipped(
                br,
                if br.contains(cursor.0, cursor.1) {
                    theme.accent_fill.alpha(0.88)
                } else {
                    theme.accent_fill
                },
                6.0,
                viewport,
            );
            frame.text(
                FontKind::Ui,
                11.5,
                br.x + 9.0,
                center_baseline(frame, FontKind::Ui, 11.5, br),
                &bl,
                Color::hex(0xFFFFFF),
                viewport,
            );
            hits.push(HitRegion {
                rect: br.intersect(viewport),
                action: HitAction::ConvergeAllDuplicates,
                clickable: true,
            });
        }
        y += 24.0;

        let dr = Rect::new(content_x, y, content_w, drift_list_h);
        frame.rect_clipped(dr, theme.group, GROUP_RADIUS, viewport);
        frame.stroke(
            &rounded_outline(dr.x, dr.y, dr.w, dr.h, GROUP_RADIUS),
            1.0,
            theme.group_edge,
            viewport,
        );
        if drift_skills.is_empty() {
            frame.text(
                FontKind::Ui,
                12.5,
                dr.x + 16.0,
                center_baseline(frame, FontKind::Ui, 12.5, dr),
                "健康：全局与单项目内部均无重复拷贝或分叉漂移。",
                theme.sage,
                viewport,
            );
        } else {
            let shown = drift_skills.iter().take(8).collect::<Vec<_>>();
            for (i, fam) in shown.iter().enumerate() {
                let rr = Rect::new(dr.x, dr.y + i as f32 * 48.0, dr.w, 48.0);
                if viewport.contains(cursor.0, cursor.1) && rr.contains(cursor.0, cursor.1) {
                    frame.rect_clipped(rr, theme.hover, 0.0, viewport);
                }
                if i + 1 < shown.len() {
                    frame.rect_clipped(
                        Rect::new(rr.x + 16.0, rr.bottom() - 1.0, rr.w - 32.0, 1.0),
                        theme.separator,
                        0.0,
                        viewport,
                    );
                }
                let has_ext_git = fam.instances.iter().any(|i| i.external_git_symlink);
                let (tag, col, tip) = if has_ext_git {
                    ("Git 外链风险", theme.danger, "Git 仓库内存在指向外部目录的软链，队友拉取会断链，点击一键实体化")
                } else {
                    match fam.status {
                        DriftStatus::Diverged => ("全局内容分叉", theme.danger, "多个全局客户端存在不同内容，点击核对并收敛至 ~/.agents"),
                        DriftStatus::Duplicate => ("全局重复副本", theme.warning, "多个全局客户端存在相同副本，可安全转为 ~/.agents 软链"),
                        DriftStatus::ProjectLocalDup { .. } => ("项目内可合并", theme.text_muted, "同项目内有重复子目录（非强制）"),
                        DriftStatus::ProjectMulti { .. } => ("项目独立副本", theme.text_dim, "各自独立自包含"),
                        DriftStatus::Incomplete => ("缺少摘要", theme.text_muted, "SKILL.md 缺少 YAML description"),
                        DriftStatus::Unified => ("已统一", theme.sage, ""),
                    }
                };
                draw_chevron_right(frame, rr.right() - 18.0, rr.y + 24.0, theme.text_dim, viewport);
                let tw = frame.measure(FontKind::Ui, 11.5, tag);
                frame.text(
                    FontKind::Ui,
                    11.5,
                    rr.right() - 32.0 - tw,
                    center_baseline(frame, FontKind::Ui, 11.5, rr),
                    tag,
                    col,
                    viewport,
                );
                frame.text(FontKind::Ui, 13.0, rr.x + 16.0, rr.y + 21.0, &fam.name, theme.text, viewport);
                frame.text(FontKind::Ui, 11.0, rr.x + 16.0, rr.y + 38.0, tip, theme.text_dim, viewport);

                hits.push(HitRegion {
                    rect: rr.intersect(viewport),
                    action: HitAction::JumpToSkillSync(fam.name.clone()),
                    clickable: true,
                });
            }
        }
        y += drift_list_h + 24.0;

        // 3. Built-in Educational Guide
        frame.text(
            FontKind::Ui,
            11.5,
            content_x + 4.0,
            y + 14.0,
            "科普 · Skills 分层治理与防漂移指南",
            theme.text_dim,
            viewport,
        );
        y += 24.0;

        // Card A: Progressive Disclosure & Anti-Drift
        let c1 = Rect::new(content_x, y, content_w, guide_card_1_h);
        frame.rect_clipped(c1, theme.group, GROUP_RADIUS, viewport);
        frame.stroke(
            &rounded_outline(c1.x, c1.y, c1.w, c1.h, GROUP_RADIUS),
            1.0,
            theme.group_edge,
            viewport,
        );
        let bullets = [
            ("三层渐进式披露", "所有主流 Agent 启动时只读 SKILL.md 顶部的 name + description（L1，每条约 80–120 tokens），命中才读正文（L2），用到脚本才读 scripts/（L3）。"),
            ("漂移的两大代价", "1）改 A 忘 B：同一 Skill 拷贝在多处，换工具就跑旧规范；2）路由打架：重复或模糊摘要会持续消耗 L1 Token 并导致误触发。"),
            ("全局单一真实源", "跨所有项目都要用的通用技能，放进 ~/.agents/skills 作为唯一编辑源，其余客户端通过子目录软链映射消费。"),
        ];
        let mut cy = c1.y + 26.0;
        for (head, desc) in bullets {
            frame.text(FontKind::Ui, 12.5, c1.x + 18.0, cy, head, theme.text, viewport);
            let wrapped = wrap_text(frame, FontKind::Ui, 11.5, desc, c1.w - 148.0);
            let mut dy = cy;
            for line in wrapped.iter().take(2) {
                frame.text(FontKind::Ui, 11.5, c1.x + 128.0, dy, line, theme.text_muted, viewport);
                dy += 17.0;
            }
            cy += 44.0;
        }
        y += guide_card_1_h + 16.0;

        // Card A2: Project-Only A+B Sharing Architecture
        let cp = Rect::new(content_x, y, content_w, guide_card_proj_h);
        frame.rect_clipped(cp, theme.group, GROUP_RADIUS, viewport);
        frame.stroke(
            &rounded_outline(cp.x, cp.y, cp.w, cp.h, GROUP_RADIUS),
            1.0,
            theme.group_edge,
            viewport,
        );
        frame.text(
            FontKind::Ui,
            12.5,
            cp.x + 18.0,
            cp.y + 24.0,
            "全局客户端 vs 项目仓库：为什么采用两套边界？",
            theme.text,
            viewport,
        );
        let proj_rules = [
            ("1. 全局 Harness 防漂移", "Codex / Claude Code / Cursor 等全局客户端都在本机 ~ 下，统一收敛到 ~/.agents/skills + 子目录软链，可彻底避免改一处忘另一处。"),
            ("2. 项目保持仓内实体", "项目目录通常需要 git push 给协作者或 CI，绝不往仓库外建软链（避免队友拉取断链）。跨项目需同步内容时，用「镜像同步」直接拷贝实体文件。"),
            ("3. 单项目内轻量相对软链", "若同一项目内同时有 .agents 和 .claude 两份实体副本，可按需转为仓内相对软链（../../.agents/skills/...），完全留在仓库内且非强制。"),
        ];
        let mut py = cp.y + 52.0;
        for (head, desc) in proj_rules {
            frame.text(FontKind::Ui, 12.0, cp.x + 18.0, py, head, theme.accent, viewport);
            let wrapped = wrap_text(frame, FontKind::Ui, 11.5, desc, cp.w - 168.0);
            let mut dy = py;
            for line in wrapped.iter().take(2) {
                frame.text(FontKind::Ui, 11.5, cp.x + 148.0, dy, line, theme.text_muted, viewport);
                dy += 17.0;
            }
            py += 40.0;
        }
        y += guide_card_proj_h + 16.0;

        // Card B: Harness Compatibility Matrix
        let c2 = Rect::new(content_x, y, content_w, guide_card_2_h);
        frame.rect_clipped(c2, theme.group, GROUP_RADIUS, viewport);
        frame.stroke(
            &rounded_outline(c2.x, c2.y, c2.w, c2.h, GROUP_RADIUS),
            1.0,
            theme.group_edge,
            viewport,
        );
        frame.text(
            FontKind::Ui,
            12.5,
            c2.x + 18.0,
            c2.y + 26.0,
            "主流 Harness 读取目录与兼容性速查",
            theme.text,
            viewport,
        );
        let rows = [
            ("Harness", "全局目录", "直读 .agents", "最佳实践说明"),
            ("Claude Code", "~/.claude/skills", "否", "建议按单个 Skill 建子目录软链，避免整个 skills 父目录软链索引异常"),
            ("OpenAI Codex", "~/.codex/skills", "是", "原生支持 ~/.agents/skills 与项目 .agents/skills"),
            ("Cursor", "~/.cursor/skills", "是", "同时回退扫描 .claude 与 .codex，重复安装易冲突"),
            ("Antigravity", "~/.gemini/antigravity/skills", "部分", "建议将通用技能收敛至 ~/.agents 后按需软链"),
            ("OpenCode", "~/.config/opencode/skills", "是", "自动向上遍历项目根目录并兼容 .agents/skills"),
        ];
        let mut ty = c2.y + 52.0;
        for (idx, (name, path, native, note)) in rows.into_iter().enumerate() {
            let is_hdr = idx == 0;
            if idx > 0 {
                frame.rect_clipped(
                    Rect::new(c2.x + 18.0, ty - 16.0, c2.w - 36.0, 1.0),
                    theme.separator,
                    0.0,
                    viewport,
                );
            }
            let c_name = if is_hdr { theme.text_dim } else { theme.text };
            let c_meta = if is_hdr { theme.text_dim } else { theme.text_muted };
            let c_nat = if is_hdr {
                theme.text_dim
            } else if native == "是" {
                theme.sage
            } else if native == "否" {
                theme.warning
            } else {
                theme.text_muted
            };
            frame.text(FontKind::Ui, 11.5, c2.x + 18.0, ty, name, c_name, viewport);
            frame.text(FontKind::Mono, 11.0, c2.x + 128.0, ty, path, c_meta, viewport);
            frame.text(FontKind::Ui, 11.5, c2.x + 332.0, ty, native, c_nat, viewport);
            let note_w = (c2.right() - 18.0 - (c2.x + 412.0)).max(80.0);
            let ns = truncate_text(frame, FontKind::Ui, 11.0, note, note_w);
            frame.text(FontKind::Ui, 11.0, c2.x + 412.0, ty, &ns, c_meta, viewport);
            ty += 36.0;
        }
    });

    draw_scrollbar(frame, viewport, state.page_scroll_y, state.page_max_scroll, total_h, theme);
}

// ============================================================================
// PAGE 4: SECONDARY MAINTENANCE (CACHES + UNINSTALL CLIENTS)
// ============================================================================

fn draw_maintenance_page(
    frame: &mut Frame<'_>,
    state: &mut AppState,
    icons: &mut IconAtlas,
    theme: Theme,
    area: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let top_r = Rect::new(area.x, area.y, area.w, TOP_BAR_H);
    let title_box = Rect::new(area.x + PAD_X, area.y + 15.0, 180.0, 30.0);
    frame.text(
        FontKind::Ui,
        16.0,
        title_box.x,
        center_baseline(frame, FontKind::Ui, 16.0, title_box),
        "空间维护",
        theme.text,
        top_r,
    );

    let (ai_c, dev_c, cli_c) = state
        .report
        .as_ref()
        .map(|r| {
            (
                r.ai_caches.iter().filter(|g| !g.cleaned).count(),
                r.dev_caches.iter().filter(|g| !g.cleaned).count(),
                r.clients.iter().filter(|c| !c.cleaned).count(),
            )
        })
        .unwrap_or((0, 0, 0));

    draw_segmented(
        frame,
        area.right() - PAD_X,
        area.y + 16.0,
        &[
            ("AI 缓存".into(), ai_c.to_string(), state.maint_tab == MaintenanceTab::AiCache, HitAction::MaintenanceTab(MaintenanceTab::AiCache)),
            ("开发缓存".into(), dev_c.to_string(), state.maint_tab == MaintenanceTab::DevCache, HitAction::MaintenanceTab(MaintenanceTab::DevCache)),
            ("卸载客户端".into(), cli_c.to_string(), state.maint_tab == MaintenanceTab::Clients, HitAction::MaintenanceTab(MaintenanceTab::Clients)),
        ],
        state.cursor,
        theme,
        top_r,
        hits,
    );

    let viewport = Rect::new(
        area.x,
        area.y + TOP_BAR_H,
        area.w,
        (area.h - TOP_BAR_H - FOOTER_H).max(80.0),
    );
    state.page_viewport = viewport;

    let Some(report) = state.report.clone() else {
        draw_empty(frame, viewport, "正在扫描空间数据…", theme);
        return;
    };

    struct MaintRow {
        id: String,
        icon_id: String,
        title: String,
        tag: Option<(String, Color)>,
        sub: String,
        size: String,
        size_col: Color,
        mono: bool,
        checked: bool,
    }

    let (heading, rows): (&str, Vec<MaintRow>) = match state.maint_tab {
        MaintenanceTab::AiCache => (
            "可安全重建的 AI 缓存（不涉及对话记录与账号配置）",
            report
                .ai_caches
                .iter()
                .filter(|g| !g.cleaned)
                .map(|g| MaintRow {
                    id: g.id.clone(),
                    icon_id: g.icon_id.clone(),
                    title: g.title.clone(),
                    tag: None,
                    sub: g
                        .targets
                        .first()
                        .map(|t| shorten_home(&t.path))
                        .unwrap_or_default(),
                    size: if g.size_pending {
                        "统计中…".into()
                    } else {
                        format_bytes(g.total_bytes)
                    },
                    size_col: size_tint(g.total_bytes, g.size_pending, theme),
                    mono: !g.size_pending,
                    checked: state.selected_ai_caches.contains(&g.id),
                })
                .collect(),
        ),
        MaintenanceTab::DevCache => (
            "常见开发包与构建缓存（默认不勾选，按需清理）",
            report
                .dev_caches
                .iter()
                .filter(|g| !g.cleaned)
                .map(|g| MaintRow {
                    id: g.id.clone(),
                    icon_id: g.icon_id.clone(),
                    title: g.title.clone(),
                    tag: None,
                    sub: g
                        .targets
                        .first()
                        .map(|t| shorten_home(&t.path))
                        .unwrap_or_default(),
                    size: if g.size_pending {
                        "统计中…".into()
                    } else {
                        format_bytes(g.total_bytes)
                    },
                    size_col: size_tint(g.total_bytes, g.size_pending, theme),
                    mono: !g.size_pending,
                    checked: state.selected_dev_caches.contains(&g.id),
                })
                .collect(),
        ),
        MaintenanceTab::Clients => (
            "已自动置顶疑似卸载残留，勾选后整套目录移入系统废纸篓",
            report
                .clients
                .iter()
                .filter(|c| !c.cleaned)
                .map(|c| {
                    let paths: Vec<String> = c
                        .paths
                        .iter()
                        .take(2)
                        .map(|p| shorten_home(&p.path))
                        .collect();
                    let tag = if c.uninstalled_reason.is_some() {
                        Some(("App 已卸载".into(), theme.danger))
                    } else if c.auto_discovered {
                        Some(("自动发现".into(), theme.text_dim))
                    } else {
                        None
                    };
                    MaintRow {
                        id: c.id.clone(),
                        icon_id: c.icon_id.clone(),
                        title: c.name.clone(),
                        tag,
                        sub: c
                            .uninstalled_reason
                            .clone()
                            .unwrap_or_else(|| format!("{} · {}", c.description, paths.join("，"))),
                        size: if c.size_pending {
                            "统计中…".into()
                        } else {
                            format_bytes(c.total_bytes)
                        },
                        size_col: size_tint(c.total_bytes, c.size_pending, theme),
                        mono: !c.size_pending,
                        checked: state.selected_clients.contains(&c.id),
                    }
                })
                .collect(),
        ),
    };

    let row_h = 54.0;
    let total_h = 30.0 + rows.len() as f32 * row_h + 18.0;
    state.page_max_scroll = (total_h - viewport.h).max(0.0);
    state.page_scroll_y = state.page_scroll_y.clamp(0.0, state.page_max_scroll);

    if rows.is_empty() {
        draw_empty(frame, viewport, "当前分类非常干净，没有可清理的项目", theme);
    } else {
        let scroll_y = state.page_scroll_y;
        let cursor = state.cursor;
        let scale = frame.scale();
        let cx = viewport.x + PAD_X;
        let cw = (viewport.w - PAD_X * 2.0).max(160.0);

        frame.within(viewport, |frame| {
            let mut y = viewport.y + 4.0 - scroll_y;
            frame.text(FontKind::Ui, 11.5, cx + 4.0, y + 16.0, heading, theme.text_dim, viewport);
            y += 26.0;

            let gh = rows.len() as f32 * row_h;
            let gr = Rect::new(cx, y, cw, gh);
            frame.rect_clipped(gr, theme.group, GROUP_RADIUS, viewport);
            frame.stroke(
                &rounded_outline(gr.x, gr.y, gr.w, gr.h, GROUP_RADIUS),
                1.0,
                theme.group_edge,
                viewport,
            );

            for (i, row) in rows.iter().enumerate() {
                let rr = Rect::new(cx, y + i as f32 * row_h, cw, row_h);
                if rr.bottom() < viewport.y || rr.y > viewport.bottom() {
                    continue;
                }
                if viewport.contains(cursor.0, cursor.1) && rr.contains(cursor.0, cursor.1) {
                    frame.rect_clipped(rr, theme.hover, 0.0, viewport);
                }
                if i + 1 < rows.len() {
                    frame.rect_clipped(
                        Rect::new(cx + 76.0, rr.bottom() - 1.0, cw - 92.0, 1.0),
                        theme.separator,
                        0.0,
                        viewport,
                    );
                }
                draw_check_circle(frame, rr.x + 14.0, rr.y + (row_h - 16.0) * 0.5, row.checked, theme, viewport);
                draw_square_icon(frame, icons, &row.icon_id, rr.x + 42.0, rr.y + (row_h - 26.0) * 0.5, 26.0, scale, viewport);

                let rf = if row.mono { FontKind::Mono } else { FontKind::Ui };
                let rw = frame.measure(rf, 12.0, &row.size);
                frame.text(
                    rf,
                    12.0,
                    rr.right() - 16.0 - rw,
                    center_baseline(frame, rf, 12.0, rr),
                    &row.size,
                    row.size_col,
                    viewport,
                );

                let tx = rr.x + 78.0;
                let mw = (rr.right() - rw - 30.0 - tx).max(60.0);
                let row_title_s = truncate_text(frame, FontKind::Ui, 13.0, &row.title, mw * 0.72);
                let after = frame.text(
                    FontKind::Ui,
                    13.0,
                    tx,
                    rr.y + 23.5,
                    &row_title_s,
                    theme.text,
                    viewport,
                );
                if let Some((tag, col)) = &row.tag {
                    frame.text(FontKind::Ui, 11.0, after + 8.0, rr.y + 23.0, tag, *col, viewport);
                }
                let sub_s = truncate_text(frame, FontKind::Ui, 11.5, &row.sub, mw);
                frame.text(FontKind::Ui, 11.5, tx, rr.y + 41.5, &sub_s, theme.text_dim, viewport);

                hits.push(HitRegion {
                    rect: rr.intersect(viewport),
                    action: HitAction::ToggleMaintItem(row.id.clone()),
                    clickable: true,
                });
            }
        });
        draw_scrollbar(frame, viewport, state.page_scroll_y, state.page_max_scroll, total_h, theme);
    }

    // Bottom Action Bar for Maintenance
    let fr = Rect::new(area.x, area.bottom() - FOOTER_H, area.w, FOOTER_H);
    frame.rect(
        Rect::new(fr.x + PAD_X, fr.y, fr.w - PAD_X * 2.0, 1.0),
        theme.separator,
    );
    draw_maintenance_footer(frame, state, theme, fr, hits);
}

fn draw_maintenance_footer(
    frame: &mut Frame<'_>,
    state: &AppState,
    theme: Theme,
    rect: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let (sel_count, total_count, sel_bytes) = state.maintenance_selection_summary();
    let all_sel = total_count > 0 && sel_count == total_count;
    let toggle_label = if all_sel { "取消全选" } else { "全选" };
    let tw = frame.measure(FontKind::Ui, 12.5, toggle_label);
    let tr = Rect::new(rect.x + PAD_X - 8.0, rect.y + 11.0, tw + 16.0, 30.0);
    if total_count > 0 && tr.contains(state.cursor.0, state.cursor.1) {
        frame.rounded(tr, theme.hover, 6.0);
    }
    frame.text(
        FontKind::Ui,
        12.5,
        tr.x + 8.0,
        center_baseline(frame, FontKind::Ui, 12.5, tr),
        toggle_label,
        if total_count > 0 { theme.accent } else { theme.text_dim },
        rect,
    );
    hits.push(HitRegion {
        rect: tr,
        action: HitAction::ToggleMaintSelectAll,
        clickable: total_count > 0,
    });

    let summary = if sel_count == 0 {
        "移入系统废纸篓，随时可还原".to_string()
    } else if sel_bytes > 0 {
        format!("已选 {sel_count} 项 · {}", format_bytes(sel_bytes))
    } else {
        format!("已选 {sel_count} 项")
    };
    frame.text(
        FontKind::Ui,
        12.0,
        tr.right() + 10.0,
        center_baseline(frame, FontKind::Ui, 12.0, rect),
        &summary,
        if sel_count > 0 { theme.text_muted } else { theme.text_dim },
        rect,
    );

    let btn_y = rect.y + 11.0;
    let lbl = match state.maint_tab {
        MaintenanceTab::Clients => "卸载客户端",
        MaintenanceTab::AiCache | MaintenanceTab::DevCache => "移入废纸篓",
    };
    let bw = frame.measure(FontKind::Ui, 12.5, lbl) + 28.0;
    let br = Rect::new(rect.right() - PAD_X - bw, btn_y, bw, 30.0);
    let enabled = sel_count > 0 && !state.busy;
    let fill = if !enabled {
        theme.nav_active
    } else if state.maint_tab == MaintenanceTab::Clients {
        theme.danger_fill
    } else {
        theme.accent_fill
    };
    frame.rounded(br, fill, 7.0);
    let lw = frame.measure(FontKind::Ui, 12.5, lbl);
    frame.text(
        FontKind::Ui,
        12.5,
        br.x + (br.w - lw) * 0.5,
        center_baseline(frame, FontKind::Ui, 12.5, br),
        lbl,
        if enabled { Color::hex(0xFFFFFF) } else { theme.text_dim },
        br,
    );
    if enabled {
        hits.push(HitRegion {
            rect: br,
            action: HitAction::RequestClean,
            clickable: true,
        });
    }
}

fn draw_confirm_dialog(
    frame: &mut Frame<'_>,
    dialog: &ConfirmDialog,
    cursor: (f32, f32),
    dark: bool,
    theme: Theme,
    bounds: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let scrim = Color::hex(0x000000).alpha(if dark { 0.56 } else { 0.34 });
    frame.rect(bounds, scrim);
    hits.push(HitRegion {
        rect: bounds,
        action: HitAction::CancelDialog,
        clickable: false,
    });

    let card_w = 480.0_f32.min((bounds.w - 48.0).max(280.0));
    let pad = 22.0;
    let inner_w = card_w - pad * 2.0;

    let sub_lines = wrap_text(frame, FontKind::Ui, 12.5, &dialog.subtitle, inner_w);
    let max_items = 6usize;
    let shown_count = dialog.items.len().min(max_items);
    let has_more = dialog.items.len() > max_items;
    let item_lines_count = shown_count + usize::from(has_more);
    let list_h = if item_lines_count > 0 {
        16.0 + item_lines_count as f32 * 20.0
    } else {
        0.0
    };
    let note_lines = if dialog.footer_note.is_empty() {
        Vec::new()
    } else {
        wrap_text(frame, FontKind::Ui, 11.5, &dialog.footer_note, inner_w)
    };

    let card_h = 22.0
        + 24.0
        + 6.0
        + sub_lines.len() as f32 * 18.0
        + if list_h > 0.0 { 14.0 + list_h } else { 0.0 }
        + if note_lines.is_empty() {
            0.0
        } else {
            12.0 + note_lines.len() as f32 * 17.0
        }
        + 18.0
        + 32.0
        + 20.0;

    let card = Rect::new(
        bounds.x + (bounds.w - card_w) * 0.5,
        bounds.y + (bounds.h - card_h) * 0.46,
        card_w,
        card_h,
    );

    frame.shadow(card, 12.0, 28.0, 10.0, Color::hex(0x000000).alpha(0.28), None);
    frame.rounded(card, theme.group, 12.0);
    frame.stroke(
        &rounded_outline(card.x, card.y, card.w, card.h, 12.0),
        1.0,
        theme.group_edge,
        bounds,
    );
    hits.push(HitRegion {
        rect: card,
        action: HitAction::DialogNoop,
        clickable: false,
    });

    let mut y = card.y + 22.0;
    frame.text(
        FontKind::Ui,
        15.5,
        card.x + pad,
        y + 15.0,
        &dialog.title,
        if dialog.is_danger {
            theme.danger
        } else {
            theme.text
        },
        card,
    );
    y += 30.0;

    for line in &sub_lines {
        frame.text(
            FontKind::Ui,
            12.5,
            card.x + pad,
            y + 12.0,
            line,
            theme.text_muted,
            card,
        );
        y += 18.0;
    }

    if list_h > 0.0 {
        y += 14.0;
        let list_rect = Rect::new(card.x + pad, y, inner_w, list_h);
        frame.rounded(list_rect, theme.recessed, 8.0);
        let mut ly = list_rect.y + 9.0;
        for item in dialog.items.iter().take(max_items) {
            let trimmed = truncate_text(frame, FontKind::Mono, 11.5, item, inner_w - 22.0);
            frame.text(
                FontKind::Mono,
                11.5,
                list_rect.x + 11.0,
                ly + 12.0,
                &trimmed,
                theme.text,
                list_rect,
            );
            ly += 20.0;
        }
        if has_more {
            let more = format!("… 其余 {} 项", dialog.items.len() - max_items);
            frame.text(
                FontKind::Ui,
                11.5,
                list_rect.x + 11.0,
                ly + 12.0,
                &more,
                theme.text_dim,
                list_rect,
            );
        }
        y += list_h;
    }

    if !note_lines.is_empty() {
        y += 12.0;
        for line in &note_lines {
            frame.text(
                FontKind::Ui,
                11.5,
                card.x + pad,
                y + 11.0,
                line,
                theme.text_dim,
                card,
            );
            y += 17.0;
        }
    }

    let btn_y = card.bottom() - 20.0 - 32.0;
    let cw = (frame.measure(FontKind::Ui, 12.5, &dialog.confirm_label) + 28.0).max(96.0);
    let confirm_rect = Rect::new(card.right() - pad - cw, btn_y, cw, 32.0);
    let cancel_rect = Rect::new(confirm_rect.x - 10.0 - 68.0, btn_y, 68.0, 32.0);

    draw_ghost_button(
        frame,
        cancel_rect,
        "取消",
        cursor,
        theme,
        hits,
        HitAction::CancelDialog,
    );

    let btn_fill = if dialog.is_danger {
        theme.danger_fill
    } else {
        theme.accent_fill
    };
    frame.rounded(confirm_rect, btn_fill, 7.0);
    let lw = frame.measure(FontKind::Ui, 12.5, &dialog.confirm_label);
    frame.text(
        FontKind::Ui,
        12.5,
        confirm_rect.x + (confirm_rect.w - lw) * 0.5,
        center_baseline(frame, FontKind::Ui, 12.5, confirm_rect),
        &dialog.confirm_label,
        Color::hex(0xFFFFFF),
        confirm_rect,
    );
    hits.push(HitRegion {
        rect: confirm_rect,
        action: HitAction::ConfirmDialog,
        clickable: true,
    });
}

// ============================================================================
// SHARED PRIMITIVES (WINC-STYLE CONTROLS & TYPOGRAPHY)
// ============================================================================

fn size_tint(bytes: u64, pending: bool, theme: Theme) -> Color {
    if pending {
        theme.text_dim
    } else if bytes >= 1024 * 1024 * 1024 {
        theme.danger
    } else if bytes >= 200 * 1024 * 1024 {
        theme.warning
    } else {
        theme.text_muted
    }
}

fn draw_segmented(
    frame: &mut Frame<'_>,
    right_x: f32,
    y: f32,
    tabs: &[(String, String, bool, HitAction)],
    cursor: (f32, f32),
    theme: Theme,
    clip: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let h = 28.0;
    let pad = 2.0;
    let widths: Vec<(f32, f32, f32)> = tabs
        .iter()
        .map(|(label, count, _, _)| {
            let lw = frame.measure(FontKind::Ui, 12.0, label);
            let cw = if count.is_empty() {
                0.0
            } else {
                frame.measure(FontKind::Mono, 11.0, count) + 5.0
            };
            (lw, cw, lw + cw + 20.0)
        })
        .collect();
    let total_w: f32 = widths.iter().map(|(_, _, w)| *w).sum::<f32>() + pad * 2.0;
    let track = Rect::new(right_x - total_w, y, total_w, h);
    frame.rounded(track, theme.seg_track, 7.5);

    let mut cx = track.x + pad;
    for ((label, count, active, action), (lw, cw, w)) in tabs.iter().zip(widths) {
        let slot = Rect::new(cx, y + pad, w, h - pad * 2.0);
        if *active {
            frame.rect_clipped(slot, theme.seg_edge, 6.0, clip);
            frame.rect_clipped(slot.inset(0.5, 0.5), theme.seg_active, 5.5, clip);
        } else if slot.contains(cursor.0, cursor.1) {
            frame.rect_clipped(slot, theme.hover, 6.0, clip);
        }
        let lx = slot.x + (slot.w - (lw + cw)) * 0.5;
        frame.text(
            FontKind::Ui,
            12.0,
            lx,
            center_baseline(frame, FontKind::Ui, 12.0, slot),
            label,
            if *active { theme.text } else { theme.text_muted },
            clip,
        );
        if !count.is_empty() {
            frame.text(
                FontKind::Mono,
                11.0,
                lx + lw + 5.0,
                center_baseline(frame, FontKind::Mono, 11.0, slot),
                count,
                theme.text_dim,
                clip,
            );
        }
        hits.push(HitRegion {
            rect: slot,
            action: action.clone(),
            clickable: true,
        });
        cx += w;
    }
}

/// Winc-style macOS toggle switch.
fn draw_switch(frame: &mut Frame<'_>, track: Rect, on: bool, theme: Theme, clip: Rect) {
    let r = track.h * 0.5;
    frame.rect_clipped(
        track,
        if on { theme.accent_fill } else { theme.switch_off },
        r,
        clip,
    );
    let knob_sz = track.h - 4.0;
    let kx = if on {
        track.right() - 2.0 - knob_sz
    } else {
        track.x + 2.0
    };
    frame.rect_clipped(
        Rect::new(kx, track.y + 2.0, knob_sz, knob_sz),
        theme.switch_knob,
        knob_sz * 0.5,
        clip,
    );
}

fn draw_ghost_button(
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    cursor: (f32, f32),
    theme: Theme,
    hits: &mut Vec<HitRegion>,
    action: HitAction,
) {
    if rect.contains(cursor.0, cursor.1) {
        frame.rounded(rect, theme.hover, 6.0);
    }
    let lw = frame.measure(FontKind::Ui, 12.0, label);
    frame.text(
        FontKind::Ui,
        12.0,
        rect.x + (rect.w - lw) * 0.5,
        center_baseline(frame, FontKind::Ui, 12.0, rect),
        label,
        theme.text_muted,
        rect,
    );
    hits.push(HitRegion {
        rect,
        action,
        clickable: true,
    });
}

fn draw_check_circle(
    frame: &mut Frame<'_>,
    x: f32,
    y: f32,
    checked: bool,
    theme: Theme,
    clip: Rect,
) {
    let sz = 16.0;
    let r = Rect::new(x, y, sz, sz);
    if checked {
        frame.rect_clipped(r, theme.accent_fill, sz * 0.5, clip);
        let check = [
            Stroke::Line(x + 4.3, y + 8.1, x + 6.9, y + 10.8),
            Stroke::Line(x + 6.9, y + 10.8, x + 11.8, y + 5.4),
        ];
        frame.stroke(&check, 1.6, Color::hex(0xFFFFFF), clip);
    } else {
        frame.stroke(
            &[Stroke::Circle(x + sz * 0.5, y + sz * 0.5, sz * 0.5 - 0.8)],
            1.25,
            theme.text_dim.alpha(0.65),
            clip,
        );
    }
}

fn draw_square_icon(
    frame: &mut Frame<'_>,
    icons: &mut IconAtlas,
    icon_id: &str,
    x: f32,
    y: f32,
    logical_size: f32,
    scale: f32,
    clip: Rect,
) {
    let px = (logical_size * scale).round() as u32;
    if let Some(bmp) = icons.get_sized(icon_id, px) {
        frame.pixels((x, y), bmp.width, bmp.height, &bmp.rgba, clip);
    } else {
        frame.rect_clipped(
            Rect::new(x, y, logical_size, logical_size),
            Color::hex(0x94A3B8).alpha(0.22),
            logical_size * 0.22,
            clip,
        );
    }
}

fn draw_nav_icon(frame: &mut Frame<'_>, page: Page, (cx, cy): (f32, f32), color: Color, clip: Rect) {
    match page {
        Page::Skills => {
            // Layered skill stack icon
            let shapes = [
                Stroke::Line(cx - 5.5, cy - 2.5, cx, cy - 5.2),
                Stroke::Line(cx, cy - 5.2, cx + 5.5, cy - 2.5),
                Stroke::Line(cx + 5.5, cy - 2.5, cx, cy + 0.2),
                Stroke::Line(cx, cy + 0.2, cx - 5.5, cy - 2.5),
                Stroke::Line(cx - 5.5, cy + 1.2, cx, cy + 3.9),
                Stroke::Line(cx, cy + 3.9, cx + 5.5, cy + 1.2),
                Stroke::Line(cx - 5.5, cy + 4.4, cx, cy + 7.0),
                Stroke::Line(cx, cy + 7.0, cx + 5.5, cy + 4.4),
            ];
            frame.stroke(&shapes, 1.25, color, clip);
        }
        Page::Mcp => {
            // Connected nodes / plug icon
            let shapes = [
                Stroke::Circle(cx - 3.6, cy - 3.0, 2.0),
                Stroke::Circle(cx + 3.6, cy + 3.0, 2.0),
                Stroke::Line(cx - 1.9, cy - 1.6, cx + 1.9, cy + 1.6),
                Stroke::Line(cx + 2.5, cy - 3.5, cx + 4.5, cy - 3.5),
                Stroke::Line(cx - 4.5, cy + 3.5, cx - 2.5, cy + 3.5),
            ];
            frame.stroke(&shapes, 1.25, color, clip);
        }
        Page::Guide => {
            // Compass / radar circle icon
            let shapes = [
                Stroke::Circle(cx, cy, 5.6),
                Stroke::Line(cx - 2.2, cy + 2.2, cx + 2.2, cy - 2.2),
                Stroke::Circle(cx, cy, 1.1),
            ];
            frame.stroke(&shapes, 1.25, color, clip);
        }
        Page::Maintenance => {
            // Minimal trash / broom icon
            let shapes = [
                Stroke::Line(cx - 5.0, cy - 3.4, cx + 5.0, cy - 3.4),
                Stroke::Line(cx - 1.8, cy - 5.2, cx + 1.8, cy - 5.2),
                Stroke::Line(cx - 3.6, cy - 3.4, cx - 2.9, cy + 5.2),
                Stroke::Line(cx + 3.6, cy - 3.4, cx + 2.9, cy + 5.2),
                Stroke::Line(cx - 2.9, cy + 5.2, cx + 2.9, cy + 5.2),
            ];
            frame.stroke(&shapes, 1.25, color, clip);
        }
    }
}

fn draw_refresh_icon(frame: &mut Frame<'_>, (cx, cy): (f32, f32), color: Color, clip: Rect) {
    let shapes = [
        Stroke::Arc(cx, cy, 5.2, -PI * 0.72, PI * 0.85),
        Stroke::Line(cx + 2.4, cy - 5.6, cx + 4.9, cy - 3.6),
        Stroke::Line(cx + 4.9, cy - 3.6, cx + 2.2, cy - 2.3),
    ];
    frame.stroke(&shapes, 1.3, color, clip);
}

fn draw_theme_icon(frame: &mut Frame<'_>, (cx, cy): (f32, f32), dark: bool, color: Color, clip: Rect) {
    let r = 5.4;
    frame.stroke(&[Stroke::Circle(cx, cy, r)], 1.25, color, clip);
    let half_clip = if dark {
        Rect::new(cx, cy - r - 1.0, r + 1.0, r * 2.0 + 2.0)
    } else {
        Rect::new(cx - r - 1.0, cy - r - 1.0, r + 1.0, r * 2.0 + 2.0)
    };
    frame.rect_clipped(
        Rect::new(cx - r + 0.5, cy - r + 0.5, (r - 0.5) * 2.0, (r - 0.5) * 2.0),
        color,
        r - 0.5,
        half_clip.intersect(clip),
    );
}

fn draw_chevron_right(frame: &mut Frame<'_>, cx: f32, cy: f32, color: Color, clip: Rect) {
    let shapes = [
        Stroke::Line(cx - 2.0, cy - 4.0, cx + 2.2, cy),
        Stroke::Line(cx + 2.2, cy, cx - 2.0, cy + 4.0),
    ];
    frame.stroke(&shapes, 1.35, color, clip);
}

fn draw_scrollbar(
    frame: &mut Frame<'_>,
    viewport: Rect,
    scroll_y: f32,
    max_scroll: f32,
    total_h: f32,
    theme: Theme,
) {
    if max_scroll <= 0.5 || viewport.h <= 40.0 || total_h <= 0.0 {
        return;
    }
    let track_h = viewport.h - 14.0;
    let thumb_h = ((viewport.h / total_h) * track_h).clamp(24.0, track_h);
    let ratio = (scroll_y / max_scroll).clamp(0.0, 1.0);
    let thumb_y = viewport.y + 7.0 + ratio * (track_h - thumb_h);
    frame.rounded(
        Rect::new(viewport.right() - 7.0, thumb_y, 4.0, thumb_h),
        theme.scrollbar,
        2.0,
    );
}

fn draw_empty(frame: &mut Frame<'_>, area: Rect, msg: &str, theme: Theme) {
    let w = frame.measure(FontKind::Ui, 13.0, msg);
    frame.text(
        FontKind::Ui,
        13.0,
        area.x + (area.w - w) * 0.5,
        area.y + area.h * 0.45,
        msg,
        theme.text_dim,
        area,
    );
}

fn center_baseline(frame: &Frame<'_>, kind: FontKind, size: f32, rect: Rect) -> f32 {
    let m = frame.metrics(kind, size);
    rect.y + (rect.h + m.ascent - m.descent) * 0.5
}

fn truncate_text(
    frame: &mut Frame<'_>,
    kind: FontKind,
    size: f32,
    text: &str,
    max_w: f32,
) -> String {
    if frame.measure(kind, size, text) <= max_w {
        return text.to_string();
    }
    let ellipsis = "…";
    let ell_w = frame.measure(kind, size, ellipsis);
    let budget = (max_w - ell_w).max(0.0);
    let mut out = String::new();
    let mut width = 0.0;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let cw = frame.measure(kind, size, s);
        if width + cw > budget {
            break;
        }
        out.push(ch);
        width += cw;
    }
    out.push_str(ellipsis);
    out
}

/// Word-aware line wrapper for English words + clean character break for CJK.
fn wrap_text(
    frame: &mut Frame<'_>,
    kind: FontKind,
    size: f32,
    text: &str,
    max_w: f32,
) -> Vec<String> {
    if max_w <= 20.0 {
        return vec![text.to_string()];
    }
    // Tokenize into CJK single chars and ASCII/word runs so English words don't split mid-word
    let mut tokens: Vec<String> = Vec::new();
    let mut cur_word = String::new();
    for ch in text.chars() {
        let is_cjk = (ch as u32) >= 0x2E80;
        if ch.is_whitespace() {
            if !cur_word.is_empty() {
                tokens.push(std::mem::take(&mut cur_word));
            }
            tokens.push(ch.to_string());
        } else if is_cjk {
            if !cur_word.is_empty() {
                tokens.push(std::mem::take(&mut cur_word));
            }
            tokens.push(ch.to_string());
        } else {
            cur_word.push(ch);
        }
    }
    if !cur_word.is_empty() {
        tokens.push(cur_word);
    }

    let mut out = Vec::new();
    let mut line = String::new();
    let mut line_w = 0.0;
    for tok in tokens {
        let tw = frame.measure(kind, size, &tok);
        if !line.is_empty() && line_w + tw > max_w {
            out.push(line.trim_end().to_string());
            line.clear();
            line_w = 0.0;
            if tok.chars().all(char::is_whitespace) {
                continue;
            }
        }
        // Fallback if a single very long token (like a URL) exceeds max_w
        if tw > max_w && line.is_empty() {
            for ch in tok.chars() {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                let cw = frame.measure(kind, size, s);
                if !line.is_empty() && line_w + cw > max_w {
                    out.push(std::mem::take(&mut line));
                    line_w = 0.0;
                }
                line.push(ch);
                line_w += cw;
            }
        } else {
            line.push_str(&tok);
            line_w += tw;
        }
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}
