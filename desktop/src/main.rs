mod cleaner;
mod editor;
mod icons;
mod model;
mod provenance;
mod rich_markdown;
mod scanner;
mod skills_ops;
mod ui;

use std::sync::Arc;
use std::thread;

use winc_render::{FONT_WEIGHT_NORMAL, Renderer, set_cjk_language};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Theme as WinitTheme, Window, WindowId};

#[cfg(target_os = "macos")]
use winit::platform::macos::WindowAttributesExtMacOS;

use crate::icons::IconAtlas;
use crate::model::{
    DriftStatus, ScanReport, ScopeKind, SkillVersion, SourceCandidate, UpdateCheckResult,
    format_bytes, shorten_home,
};
use crate::provenance::{
    apply_upstream_update, bind_custom_origin, check_github_update, compute_simple_diff, open_url,
    search_smart_origins,
};
use crate::scanner::{SizePatch, run_fast_scan, sort_clients, spawn_size_hydration};
use crate::skills_ops::{
    SYNC_TARGETS, converge_family_to_agents, create_snapshot, link_within_project_relative,
    materialize_external_symlink, mirror_sync_skill_dir, open_in_external_editor, reveal_in_finder,
    save_skill_md, sync_mcp_to_client, toggle_harness_sync,
};
use crate::ui::{
    AppState, ConfirmDialog, DetailTab, HitAction, HitRegion, MaintenanceTab, Page, PendingAction,
    Theme, ToastMessage, render_app,
};

#[derive(Debug)]
enum AppEvent {
    FastScanReady { generation: u64, report: ScanReport },
    SizePatch { generation: u64, patch: SizePatch },
    ActionDone {
        summary: String,
        is_error: bool,
        rescan: bool,
    },
    UpdateChecked {
        skill_name: String,
        result: Result<UpdateCheckResult, String>,
    },
    SmartOriginsFound {
        skill_name: String,
        result: Result<Vec<SourceCandidate>, String>,
    },
    VersionsLoaded {
        skill_name: String,
        versions: Vec<SkillVersion>,
    },
}

struct VibecleanApp {
    proxy: EventLoopProxy<AppEvent>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    icons: IconAtlas,
    state: AppState,
    hits: Vec<HitRegion>,
    scan_gen: u64,
    last_cursor_pointer: bool,
    last_hover_action: Option<HitAction>,
    last_hover_code: Option<usize>,
    modifiers: Modifiers,
}

impl VibecleanApp {
    fn new(proxy: EventLoopProxy<AppEvent>) -> Self {
        Self {
            proxy,
            window: None,
            renderer: None,
            icons: IconAtlas::new(),
            state: AppState::new(false),
            hits: Vec::new(),
            scan_gen: 0,
            last_cursor_pointer: false,
            last_hover_action: None,
            last_hover_code: None,
            modifiers: Modifiers::default(),
        }
    }

    fn trigger_load_versions(&mut self) {
        let Some(fam) = self.state.selected_skill_family().cloned() else {
            return;
        };
        let dir = self
            .state
            .active_skill_dir()
            .unwrap_or_else(|| fam.canonical_dir.clone());
        let cache_key = format!("{}::{}", fam.name, dir.display());
        if self.state.cached_versions_for.as_deref() == Some(cache_key.as_str())
            && !self.state.versions_loading
        {
            return;
        }
        self.state.versions_loading = true;
        self.state.cached_versions_for = Some(cache_key.clone());
        let name = fam.name;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let versions = crate::skills_ops::load_skill_versions(&name, &dir);
            let _ = proxy.send_event(AppEvent::VersionsLoaded {
                skill_name: cache_key,
                versions,
            });
        });
        self.request_redraw();
    }

    fn trigger_scan(&mut self) {
        self.scan_gen += 1;
        let scan_gen = self.scan_gen;
        self.state.scanning = true;
        self.state.confirm_dialog = None;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let report = run_fast_scan();
            let _ = proxy.send_event(AppEvent::FastScanReady {
                generation: scan_gen,
                report: report.clone(),
            });
            spawn_size_hydration(&report, move |patch| {
                let _ = proxy.send_event(AppEvent::SizePatch {
                    generation: scan_gen,
                    patch,
                });
            });
        });
        self.request_redraw();
    }

    fn set_toast(&mut self, text: String, is_error: bool) {
        self.state.toast = Some(ToastMessage { text, is_error });
        self.request_redraw();
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn sync_renderer_bg(&mut self) {
        let theme = Theme::for_mode(self.state.dark);
        if let Some(r) = &mut self.renderer {
            r.set_background(theme.canvas);
        }
    }

    fn sync_ime(&self) {
        if let Some(w) = &self.window {
            w.set_ime_allowed(self.state.editor.active || self.state.search_focused);
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> Option<&HitRegion> {
        self.hits.iter().rev().find(|h| h.rect.contains(x, y))
    }

    fn save_active_editor(&mut self) {
        if !self.state.editor.active {
            return;
        }
        let name = self.state.editor.skill_name.clone();
        let path = self.state.editor.file_path.clone();
        let text = self.state.editor.text();
        match save_skill_md(&name, &path, &text) {
            Ok(()) => {
                self.state.editor.dirty = false;
                self.state.cached_skill_md_path = None;
                self.state.cached_versions_for = None;
                self.set_toast("已保存 SKILL.md，并自动留存本地快照".to_string(), false);
                self.trigger_scan();
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    fn handle_click(&mut self) {
        let (x, y) = self.state.cursor;
        let Some(hit) = self.hit_test(x, y).cloned() else {
            if self.state.search_focused {
                self.state.search_focused = false;
                self.sync_ime();
                self.request_redraw();
            }
            return;
        };

        if !matches!(hit.action, HitAction::FocusSearch | HitAction::ClearSearch)
            && self.state.search_focused
        {
            self.state.search_focused = false;
            self.sync_ime();
        }

        match hit.action {
            HitAction::TitlebarDrag => {
                if let Some(w) = &self.window {
                    let _ = w.drag_window();
                }
            }
            HitAction::FocusSearch => {
                self.state.editor.close();
                self.state.search_focused = true;
                self.sync_ime();
                self.request_redraw();
            }
            HitAction::ClearSearch => {
                self.state.search_query.clear();
                self.state.rebuild_filtered_skills();
                self.state.master_scroll_y = 0.0;
                self.request_redraw();
            }
            HitAction::Nav(page) => {
                if self.state.page != page {
                    self.state.editor.close();
                    self.sync_ime();
                    self.state.page = page;
                    self.state.page_scroll_y = 0.0;
                    self.state.master_scroll_y = 0.0;
                    self.state.detail_scroll_y = 0.0;
                    self.state.confirm_dialog = None;
                    self.request_redraw();
                } else if page == Page::Skills && self.state.selected_container_id.is_some() {
                    // Clicking "Skills 库" again pops cleanly back to Level 1 Directory
                    self.state.editor.close();
                    self.sync_ime();
                    self.state.selected_container_id = None;
                    self.state.selected_skill_dir = None;
                    self.state.search_query.clear();
                    self.state.page_scroll_y = 0.0;
                    self.state.rebuild_filtered_skills();
                    self.request_redraw();
                }
            }
            HitAction::OpenContainer(cid) => {
                self.state.open_container(cid);
                self.sync_ime();
                if self.state.detail_tab == DetailTab::Versions {
                    self.trigger_load_versions();
                }
                self.request_redraw();
            }
            HitAction::BackToContainers => {
                self.state.editor.close();
                self.state.search_focused = false;
                self.sync_ime();
                self.state.selected_container_id = None;
                self.state.selected_skill_dir = None;
                self.state.search_query.clear();
                self.state.diff_target_label = None;
                self.state.diff_lines.clear();
                self.state.page_scroll_y = 0.0;
                self.state.rebuild_filtered_skills();
                self.request_redraw();
            }
            HitAction::SelectSkill(name) => {
                if self.state.selected_skill_name.as_deref() != Some(name.as_str())
                    || self.state.selected_skill_dir.is_some()
                {
                    self.state.editor.close();
                    self.sync_ime();
                    self.state.selected_skill_name = Some(name);
                    self.state.selected_skill_dir = None;
                    self.state.detail_scroll_y = 0.0;
                    self.state.cached_versions_for = None;
                    self.state.cached_sync_states = None;
                    self.state.diff_target_label = None;
                    self.state.diff_lines.clear();
                    self.state.refresh_selected_skill_content();
                    if self.state.detail_tab == DetailTab::Versions {
                        self.trigger_load_versions();
                    }
                    self.request_redraw();
                }
            }
            HitAction::SelectContainerSkill { name, dir } => {
                if self.state.selected_skill_dir.as_ref() != Some(&dir) {
                    self.state.editor.close();
                    self.sync_ime();
                    self.state.selected_skill_name = Some(name);
                    self.state.selected_skill_dir = Some(dir);
                    self.state.detail_scroll_y = 0.0;
                    self.state.cached_versions_for = None;
                    self.state.cached_sync_states = None;
                    self.state.diff_target_label = None;
                    self.state.diff_lines.clear();
                    self.state.refresh_selected_skill_content();
                    if self.state.detail_tab == DetailTab::Versions {
                        self.trigger_load_versions();
                    }
                    self.request_redraw();
                }
            }
            HitAction::DetailTab(tab) => {
                self.state.editor.close();
                self.sync_ime();
                self.state.detail_tab = tab;
                self.state.detail_scroll_y = 0.0;
                if tab == DetailTab::Versions {
                    self.trigger_load_versions();
                }
                self.request_redraw();
            }
            HitAction::StartEditSkill => {
                self.state.refresh_selected_skill_content();
                if let (Some(fam), Some(md_path)) = (
                    self.state.selected_skill_family().cloned(),
                    self.state.active_skill_md_path(),
                ) {
                    let content = self.state.cached_skill_md_text.to_string();
                    self.state.detail_tab = DetailTab::Read;
                    self.state.editor.open(&fam.name, md_path, &content);
                    self.state.editor_states_dirty = true;
                    self.sync_ime();
                    self.request_redraw();
                }
            }
            HitAction::SaveEditSkill => {
                self.save_active_editor();
            }
            HitAction::CancelEditSkill => {
                self.state.editor.close();
                self.sync_ime();
                self.request_redraw();
            }
            HitAction::EditorClick { row, col } => {
                if self.state.editor.active && row < self.state.editor.lines.len() {
                    self.state.editor.row = row;
                    self.state.editor.col = col.min(self.state.editor.lines[row].chars().count());
                    self.request_redraw();
                }
            }
            HitAction::OpenExternalSkill => {
                if let (Some(fam), Some(md_path)) = (
                    self.state.selected_skill_family().cloned(),
                    self.state.active_skill_md_path(),
                ) {
                    match open_in_external_editor(&fam.name, &md_path) {
                        Ok(()) => {
                            self.state.cached_versions_for = None;
                            self.set_toast(
                                "已用外部编辑器打开（自动创建了备份快照，编辑完点左下角刷新）"
                                    .to_string(),
                                false,
                            );
                        }
                        Err(e) => self.set_toast(e, true),
                    }
                }
            }
            HitAction::RevealPath(path) => {
                if let Err(e) = reveal_in_finder(&path) {
                    self.set_toast(e, true);
                }
            }
            HitAction::OpenUrl(url) => {
                if let Err(e) = open_url(&url) {
                    self.set_toast(e, true);
                }
            }
            HitAction::CopyCode(code) => {
                if let Ok(mut child) = std::process::Command::new("pbcopy")
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                {
                    use std::io::Write;
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(code.as_bytes());
                    }
                    let _ = child.wait();
                    self.set_toast("已复制代码块到剪贴板".to_string(), false);
                }
            }
            HitAction::CheckUpdate(skill_name) => {
                if self.state.update_checking_for.is_some() {
                    return;
                }
                let Some(fam) = self
                    .state
                    .report
                    .as_ref()
                    .and_then(|r| r.skill_families.iter().find(|f| f.name == skill_name))
                    .cloned()
                else {
                    return;
                };
                let Some(origin) = fam.origin.clone() else {
                    return;
                };
                let target_md = self
                    .state
                    .active_skill_md_path()
                    .unwrap_or_else(|| fam.canonical_md.clone());
                self.state.update_checking_for = Some(skill_name.clone());
                self.request_redraw();
                let proxy = self.proxy.clone();
                thread::spawn(move || {
                    let result = check_github_update(&skill_name, &origin, &target_md);
                    let _ = proxy.send_event(AppEvent::UpdateChecked { skill_name, result });
                });
            }
            HitAction::ApplyUpdate(skill_name) => {
                let Some(upd) = self
                    .state
                    .update_result
                    .as_ref()
                    .filter(|u| u.skill_name == skill_name)
                    .cloned()
                else {
                    return;
                };
                let Some(target_md) = self.state.active_skill_md_path() else {
                    return;
                };
                match apply_upstream_update(&skill_name, &target_md, &upd.remote_content) {
                    Ok(()) => {
                        self.state.update_result = None;
                        self.state.cached_skill_md_path = None;
                        self.state.rich_md.invalidate();
                        self.state.cached_versions_for = None;
                        self.set_toast(
                            format!("已更新 {skill_name} 至上游最新（旧版本已自动快照备份）"),
                            false,
                        );
                        self.trigger_scan();
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            HitAction::SmartDiscoverOrigin(skill_name) => {
                if self.state.discover_busy_for.is_some() {
                    return;
                }
                self.state.discover_busy_for = Some(skill_name.clone());
                self.request_redraw();
                let proxy = self.proxy.clone();
                thread::spawn(move || {
                    let result = search_smart_origins(&skill_name);
                    let _ = proxy.send_event(AppEvent::SmartOriginsFound { skill_name, result });
                });
            }
            HitAction::BindOrigin { skill_name, source } => {
                match bind_custom_origin(&skill_name, &source, None) {
                    Ok(()) => {
                        self.state.discover_for = None;
                        self.state.discover_candidates.clear();
                        self.set_toast(
                            format!("已将 {skill_name} 绑定到上游 {source}，现在可随时检查更新"),
                            false,
                        );
                        self.trigger_scan();
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            HitAction::CompareDiverged { label, path } => {
                self.state.refresh_selected_skill_content();
                let base_text = self.state.cached_skill_md_text.clone();
                let other_text = std::fs::read_to_string(&path).unwrap_or_default();
                self.state.diff_lines = compute_simple_diff(&base_text, &other_text);
                self.state.diff_target_label = Some(label);
                self.request_redraw();
            }
            HitAction::CloseDiff => {
                self.state.diff_target_label = None;
                self.state.diff_lines.clear();
                self.request_redraw();
            }
            HitAction::ToggleHarnessSync {
                skill_name,
                target_id,
            } => {
                let Some(fam) = self
                    .state
                    .report
                    .as_ref()
                    .and_then(|r| r.skill_families.iter().find(|f| f.name == skill_name))
                    .cloned()
                else {
                    return;
                };
                let Some(target) = SYNC_TARGETS.iter().find(|t| t.id == target_id).copied() else {
                    return;
                };
                match toggle_harness_sync(&fam, &target) {
                    Ok(msg) => {
                        self.set_toast(msg, false);
                        self.trigger_scan();
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            HitAction::ConvergeSkill(skill_name) => {
                let Some(fam) = self
                    .state
                    .report
                    .as_ref()
                    .and_then(|r| r.skill_families.iter().find(|f| f.name == skill_name))
                    .cloned()
                else {
                    return;
                };
                let items: Vec<String> = fam
                    .instances
                    .iter()
                    .filter(|i| i.scope == ScopeKind::Global && !i.is_symlink)
                    .map(|i| format!("{} · {}", i.source_label, shorten_home(&i.dir)))
                    .collect();
                self.state.confirm_dialog = Some(ConfirmDialog {
                    title: format!("收敛 {} 至 ~/.agents？", fam.name),
                    subtitle: "将以下全局客户端的重复实体副本收敛为软链，统一由 ~/.agents/skills 管理：".to_string(),
                    items,
                    footer_note: "旧的重复目录将移入系统废纸篓，不会修改任何项目目录。".to_string(),
                    confirm_label: "确认收敛".to_string(),
                    is_danger: false,
                    action: PendingAction::ConvergeSkill(skill_name),
                });
                self.request_redraw();
            }
            HitAction::LinkWithinProject {
                skill_name,
                canonical_dir,
                dup_dirs,
            } => {
                self.state.busy = true;
                self.request_redraw();
                let proxy = self.proxy.clone();
                thread::spawn(move || {
                    match link_within_project_relative(&skill_name, &canonical_dir, &dup_dirs) {
                        Ok(msg) => {
                            let _ = proxy.send_event(AppEvent::ActionDone {
                                summary: msg,
                                is_error: false,
                                rescan: true,
                            });
                        }
                        Err(e) => {
                            let _ = proxy.send_event(AppEvent::ActionDone {
                                summary: e,
                                is_error: true,
                                rescan: false,
                            });
                        }
                    }
                });
            }
            HitAction::MirrorSyncSkill {
                skill_name,
                src_dir,
                dst_dir,
            } => {
                self.state.busy = true;
                self.request_redraw();
                let proxy = self.proxy.clone();
                thread::spawn(move || match mirror_sync_skill_dir(&skill_name, &src_dir, &dst_dir) {
                    Ok(msg) => {
                        let _ = proxy.send_event(AppEvent::ActionDone {
                            summary: msg,
                            is_error: false,
                            rescan: true,
                        });
                    }
                    Err(e) => {
                        let _ = proxy.send_event(AppEvent::ActionDone {
                            summary: e,
                            is_error: true,
                            rescan: false,
                        });
                    }
                });
            }
            HitAction::MaterializeSkill {
                skill_name,
                link_dir,
            } => {
                self.state.busy = true;
                self.request_redraw();
                let proxy = self.proxy.clone();
                thread::spawn(move || match materialize_external_symlink(&skill_name, &link_dir) {
                    Ok(msg) => {
                        let _ = proxy.send_event(AppEvent::ActionDone {
                            summary: msg,
                            is_error: false,
                            rescan: true,
                        });
                    }
                    Err(e) => {
                        let _ = proxy.send_event(AppEvent::ActionDone {
                            summary: e,
                            is_error: true,
                            rescan: false,
                        });
                    }
                });
            }
            HitAction::ConvergeAllDuplicates => {
                let dups: Vec<_> = self
                    .state
                    .report
                    .as_ref()
                    .map(|r| {
                        r.skill_families
                            .iter()
                            .filter(|f| f.status == DriftStatus::Duplicate)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                if dups.is_empty() {
                    return;
                }
                let items: Vec<String> = dups
                    .iter()
                    .map(|f| {
                        let phys = f
                            .instances
                            .iter()
                            .filter(|i| i.scope == ScopeKind::Global && !i.is_symlink)
                            .count();
                        format!("{} ({phys} 份全局副本)", f.name)
                    })
                    .collect();
                self.state.confirm_dialog = Some(ConfirmDialog {
                    title: format!("批量收敛 {} 个重复 Skill？", dups.len()),
                    subtitle: "将以下全局内容一致的重复 Skill 统一收敛到 ~/.agents/skills 并保留软链：".to_string(),
                    items,
                    footer_note: "旧实体副本将移入系统废纸篓可还原，项目目录不受影响。".to_string(),
                    confirm_label: "确认批量收敛".to_string(),
                    is_danger: false,
                    action: PendingAction::ConvergeAllDuplicates,
                });
                self.request_redraw();
            }
            HitAction::CreateSnapshot(skill_name) => {
                self.state.refresh_selected_skill_content();
                let content = Arc::clone(&self.state.cached_skill_md_text);
                match create_snapshot(&skill_name, &content, "manual") {
                    Ok(_) => {
                        self.state.cached_versions_for = None;
                        self.trigger_load_versions();
                        self.set_toast(format!("已为 {skill_name} 创建本地快照"), false);
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            HitAction::SelectVersion(vid) => {
                self.state.selected_version_id = Some(vid);
                self.request_redraw();
            }
            HitAction::RestoreVersion {
                skill_name,
                version_id,
            } => {
                let Some(ver) = self
                    .state
                    .cached_versions
                    .iter()
                    .find(|v| v.id == version_id)
                    .cloned()
                else {
                    return;
                };
                let Some(target_md) = self.state.active_skill_md_path() else {
                    return;
                };
                if let Ok(cur) = std::fs::read_to_string(&target_md) {
                    let _ = create_snapshot(&skill_name, &cur, "before-restore");
                }
                match std::fs::write(&target_md, &ver.content) {
                    Ok(()) => {
                        self.state.cached_skill_md_path = None;
                        self.state.cached_versions_for = None;
                        self.set_toast(
                            format!("已回滚至 {}（当前版本已自动备份）", ver.label),
                            false,
                        );
                        self.trigger_scan();
                    }
                    Err(e) => self.set_toast(format!("回滚失败: {e}"), true),
                }
            }
            HitAction::SelectMcp(name) => {
                self.state.selected_mcp_name = Some(name);
                self.request_redraw();
            }
            HitAction::RemoveMcp(id) => {
                let Some(report) = &self.state.report else {
                    return;
                };
                let item = report
                    .mcps
                    .iter()
                    .chain(report.project_mcps.iter())
                    .find(|m| m.id == id)
                    .cloned();
                if let Some(m) = item {
                    self.state.confirm_dialog = Some(ConfirmDialog {
                        title: format!("移除 MCP 服务 {}？", m.server_name),
                        subtitle: format!("将从 {} 的配置文件中删除该 MCP 条目：", m.harness_name),
                        items: vec![
                            shorten_home(&m.config_file),
                            format!("{} · {}", m.transport, m.command_or_url),
                        ],
                        footer_note: "修改前会自动在同目录保存 .vibeclean.bak 备份文件。".to_string(),
                        confirm_label: "确认移除".to_string(),
                        is_danger: true,
                        action: PendingAction::RemoveMcp(id),
                    });
                    self.request_redraw();
                }
            }
            HitAction::SyncMcp {
                server_name,
                src,
                dest,
            } => match sync_mcp_to_client(&server_name, &src, &dest) {
                Ok(msg) => {
                    self.set_toast(msg, false);
                    self.trigger_scan();
                }
                Err(e) => self.set_toast(e, true),
            },
            HitAction::JumpToSkillSync(skill_name) => {
                self.state.page = Page::Skills;
                self.state.search_query.clear();
                let found_container = self.state.report.as_ref().and_then(|r| {
                    r.skill_containers.iter().find_map(|c| {
                        c.skills
                            .iter()
                            .find(|s| s.name.eq_ignore_ascii_case(&skill_name))
                            .map(|s| (c.id.clone(), s.dir.clone()))
                    })
                });
                if let Some((cid, sdir)) = found_container {
                    self.state.open_container(cid);
                    self.state.selected_skill_name = Some(skill_name);
                    self.state.selected_skill_dir = Some(sdir);
                } else {
                    self.state.selected_container_id = None;
                    self.state.selected_skill_name = Some(skill_name);
                    self.state.selected_skill_dir = None;
                    self.state.rebuild_filtered_skills();
                }
                self.state.detail_tab = DetailTab::Sync;
                self.state.detail_scroll_y = 0.0;
                self.state.cached_versions_for = None;
                self.state.cached_sync_states = None;
                self.state.refresh_selected_skill_content();
                self.request_redraw();
            }
            HitAction::MaintenanceTab(tab) => {
                self.state.maint_tab = tab;
                self.state.page_scroll_y = 0.0;
                self.state.confirm_dialog = None;
                self.request_redraw();
            }
            HitAction::ToggleMaintItem(id) => {
                self.state.confirm_dialog = None;
                let set = match self.state.maint_tab {
                    MaintenanceTab::AiCache => &mut self.state.selected_ai_caches,
                    MaintenanceTab::DevCache => &mut self.state.selected_dev_caches,
                    MaintenanceTab::Clients => &mut self.state.selected_clients,
                };
                if !set.remove(&id) {
                    set.insert(id);
                }
                self.request_redraw();
            }
            HitAction::ToggleMaintSelectAll => {
                self.toggle_maint_select_all();
                self.request_redraw();
            }
            HitAction::RequestClean => {
                if let Some(dialog) = self.build_maintenance_confirm_dialog() {
                    self.state.confirm_dialog = Some(dialog);
                    self.request_redraw();
                }
            }
            HitAction::CancelDialog => {
                self.state.confirm_dialog = None;
                self.request_redraw();
            }
            HitAction::DialogNoop => {}
            HitAction::ConfirmDialog => {
                let Some(dialog) = self.state.confirm_dialog.take() else {
                    return;
                };
                match dialog.action {
                    PendingAction::MaintenanceClean => self.execute_maintenance_clean(),
                    PendingAction::RemoveMcp(id) => self.execute_remove_mcp(&id),
                    PendingAction::ConvergeSkill(name) => self.execute_converge_skill(&name),
                    PendingAction::ConvergeAllDuplicates => self.execute_converge_all_duplicates(),
                }
            }
            HitAction::Rescan => {
                if !self.state.scanning && !self.state.busy {
                    self.state.toast = None;
                    self.trigger_scan();
                }
            }
            HitAction::ToggleTheme => {
                self.state.dark = !self.state.dark;
                self.sync_renderer_bg();
                self.request_redraw();
            }
            HitAction::DismissToast => {
                self.state.toast = None;
                self.request_redraw();
            }
        }
    }

    fn toggle_maint_select_all(&mut self) {
        let Some(report) = &self.state.report else {
            return;
        };
        let (sel_cnt, total_cnt, _) = self.state.maintenance_selection_summary();
        let select_all = sel_cnt < total_cnt;
        match self.state.maint_tab {
            MaintenanceTab::AiCache => {
                self.state.selected_ai_caches.clear();
                if select_all {
                    for g in report.ai_caches.iter().filter(|g| !g.cleaned) {
                        self.state.selected_ai_caches.insert(g.id.clone());
                    }
                }
            }
            MaintenanceTab::DevCache => {
                self.state.selected_dev_caches.clear();
                if select_all {
                    for g in report.dev_caches.iter().filter(|g| !g.cleaned) {
                        self.state.selected_dev_caches.insert(g.id.clone());
                    }
                }
            }
            MaintenanceTab::Clients => {
                self.state.selected_clients.clear();
                if select_all {
                    for c in report.clients.iter().filter(|c| !c.cleaned) {
                        self.state.selected_clients.insert(c.id.clone());
                    }
                }
            }
        }
    }

    fn build_maintenance_confirm_dialog(&self) -> Option<ConfirmDialog> {
        let report = self.state.report.as_ref()?;
        let (cnt, _, total_bytes) = self.state.maintenance_selection_summary();
        if cnt == 0 || self.state.busy {
            return None;
        }
        let size_str = format_bytes(total_bytes);
        match self.state.maint_tab {
            MaintenanceTab::Clients => {
                let mut selected_names = Vec::new();
                let mut paths = Vec::new();
                for c in report
                    .clients
                    .iter()
                    .filter(|c| !c.cleaned && self.state.selected_clients.contains(&c.id))
                {
                    selected_names.push(c.name.clone());
                    for p in &c.paths {
                        paths.push(format!("{} · {}", c.name, shorten_home(&p.path)));
                    }
                }
                Some(ConfirmDialog {
                    title: format!("卸载 {} 个 AI 客户端？（共 {}）", selected_names.len(), size_str),
                    subtitle: format!(
                        "即将卸载 {}，以下应用本体、配置文件与本地数据路径将全部移入废纸篓：",
                        selected_names.join("、")
                    ),
                    items: paths,
                    footer_note: "包含登录态与本地对话/历史目录，均移入系统废纸篓，误删可从废纸篓还原。".to_string(),
                    confirm_label: "确认卸载".to_string(),
                    is_danger: true,
                    action: PendingAction::MaintenanceClean,
                })
            }
            MaintenanceTab::AiCache => {
                let items: Vec<String> = report
                    .ai_caches
                    .iter()
                    .filter(|g| !g.cleaned && self.state.selected_ai_caches.contains(&g.id))
                    .map(|g| format!("{} · {}", g.title, format_bytes(g.total_bytes)))
                    .collect();
                Some(ConfirmDialog {
                    title: format!("清理 {} 项 AI 缓存？（释放 {}）", items.len(), size_str),
                    subtitle: "以下可重建的 AI 工具缓存与日志将移入系统废纸篓：".to_string(),
                    items,
                    footer_note: "仅清理安全缓存，不影响账号、Skills、MCP 配置或项目代码；随时可在废纸篓还原。".to_string(),
                    confirm_label: "确认移入废纸篓".to_string(),
                    is_danger: false,
                    action: PendingAction::MaintenanceClean,
                })
            }
            MaintenanceTab::DevCache => {
                let items: Vec<String> = report
                    .dev_caches
                    .iter()
                    .filter(|g| !g.cleaned && self.state.selected_dev_caches.contains(&g.id))
                    .map(|g| format!("{} · {}", g.title, format_bytes(g.total_bytes)))
                    .collect();
                Some(ConfirmDialog {
                    title: format!("清理 {} 项开发缓存？（释放 {}）", items.len(), size_str),
                    subtitle: "以下包管理器或构建缓存将移入系统废纸篓：".to_string(),
                    items,
                    footer_note: "删后不影响已安装软件与源码，下次构建/安装时会自动重新下载或生成。".to_string(),
                    confirm_label: "确认移入废纸篓".to_string(),
                    is_danger: false,
                    action: PendingAction::MaintenanceClean,
                })
            }
        }
    }

    fn execute_remove_mcp(&mut self, id: &str) {
        let Some(report) = &self.state.report else {
            return;
        };
        let item = report
            .mcps
            .iter()
            .chain(report.project_mcps.iter())
            .find(|m| m.id == id)
            .cloned();
        if let Some(m) = item {
            match cleaner::remove_mcp(&m) {
                Ok(msg) => {
                    self.set_toast(msg, false);
                    self.trigger_scan();
                }
                Err(e) => self.set_toast(e, true),
            }
        }
    }

    fn execute_converge_skill(&mut self, skill_name: &str) {
        let Some(fam) = self
            .state
            .report
            .as_ref()
            .and_then(|r| r.skill_families.iter().find(|f| f.name == skill_name))
            .cloned()
        else {
            return;
        };
        self.state.busy = true;
        self.request_redraw();
        let proxy = self.proxy.clone();
        thread::spawn(move || match converge_family_to_agents(&fam) {
            Ok(msg) => {
                let _ = proxy.send_event(AppEvent::ActionDone {
                    summary: msg,
                    is_error: false,
                    rescan: true,
                });
            }
            Err(e) => {
                let _ = proxy.send_event(AppEvent::ActionDone {
                    summary: e,
                    is_error: true,
                    rescan: false,
                });
            }
        });
    }

    fn execute_converge_all_duplicates(&mut self) {
        let dups: Vec<_> = self
            .state
            .report
            .as_ref()
            .map(|r| {
                r.skill_families
                    .iter()
                    .filter(|f| f.status == DriftStatus::Duplicate)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if dups.is_empty() {
            return;
        }
        self.state.busy = true;
        self.request_redraw();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let mut ok_cnt = 0usize;
            let mut err_first = None;
            for fam in dups {
                match converge_family_to_agents(&fam) {
                    Ok(_) => ok_cnt += 1,
                    Err(e) => {
                        if err_first.is_none() {
                            err_first = Some(e);
                        }
                    }
                }
            }
            let (summary, is_error) = if let Some(e) = err_first {
                (format!("已收敛 {ok_cnt} 个 Skill，部分失败：{e}"), true)
            } else {
                (
                    format!("已批量收敛 {ok_cnt} 个重复 Skill 至 ~/.agents/skills（旧副本已移入废纸篓）"),
                    false,
                )
            };
            let _ = proxy.send_event(AppEvent::ActionDone {
                summary,
                is_error,
                rescan: true,
            });
        });
    }

    fn execute_maintenance_clean(&mut self) {
        let Some(report) = self.state.report.clone() else {
            return;
        };
        self.state.confirm_dialog = None;
        self.state.busy = true;
        self.state.toast = None;
        self.request_redraw();

        let tab = self.state.maint_tab;
        let sel_ai = self.state.selected_ai_caches.clone();
        let sel_dev = self.state.selected_dev_caches.clone();
        let sel_cli = self.state.selected_clients.clone();
        let proxy = self.proxy.clone();

        thread::spawn(move || {
            let mut count = 0usize;
            let mut freed = 0u64;
            let mut err_first = None;

            match tab {
                MaintenanceTab::AiCache => {
                    for g in report
                        .ai_caches
                        .iter()
                        .filter(|g| !g.cleaned && sel_ai.contains(&g.id))
                    {
                        match cleaner::clean_cache_group(g) {
                            Ok(b) => {
                                count += 1;
                                freed += b;
                            }
                            Err(e) => err_first = err_first.or(Some(e)),
                        }
                    }
                }
                MaintenanceTab::DevCache => {
                    for g in report
                        .dev_caches
                        .iter()
                        .filter(|g| !g.cleaned && sel_dev.contains(&g.id))
                    {
                        match cleaner::clean_cache_group(g) {
                            Ok(b) => {
                                count += 1;
                                freed += b;
                            }
                            Err(e) => err_first = err_first.or(Some(e)),
                        }
                    }
                }
                MaintenanceTab::Clients => {
                    for c in report
                        .clients
                        .iter()
                        .filter(|c| !c.cleaned && sel_cli.contains(&c.id))
                    {
                        match cleaner::clean_client(c) {
                            Ok(b) => {
                                count += 1;
                                freed += b;
                            }
                            Err(e) => err_first = err_first.or(Some(e)),
                        }
                    }
                }
            }

            let (summary, is_error) = if let Some(e) = err_first {
                (format!("已移入废纸篓 {count} 项，部分失败：{e}"), true)
            } else if freed > 0 {
                (
                    format!(
                        "已将 {count} 项移入废纸篓，预计释放 {}（随时可还原）",
                        format_bytes(freed)
                    ),
                    false,
                )
            } else {
                (format!("已将 {count} 项移入系统废纸篓"), false)
            };

            let _ = proxy.send_event(AppEvent::ActionDone {
                summary,
                is_error,
                rescan: true,
            });
        });
    }
}

impl ApplicationHandler<AppEvent> for VibecleanApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("vibeclean")
            .with_inner_size(LogicalSize::new(1120.0, 720.0))
            .with_min_inner_size(LogicalSize::new(860.0, 560.0));

        #[cfg(target_os = "macos")]
        {
            attrs = attrs
                .with_titlebar_transparent(true)
                .with_title_hidden(true)
                .with_fullsize_content_view(true);
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create vibeclean window"),
        );

        let dark = matches!(window.theme(), Some(WinitTheme::Dark));
        self.state.dark = dark;
        let theme = Theme::for_mode(dark);

        let renderer = Renderer::new(
            Arc::clone(&window),
            theme.canvas,
            &[],
            &[],
            &[],
            FONT_WEIGHT_NORMAL,
            FONT_WEIGHT_NORMAL,
        )
        .expect("failed to initialize winc-render CPU renderer");

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.trigger_scan();
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::FastScanReady { generation, report } => {
                if generation != self.scan_gen {
                    return;
                }
                self.state.apply_fresh_report(report);
                self.request_redraw();
            }
            AppEvent::SizePatch { generation, patch } => {
                if generation != self.scan_gen {
                    return;
                }
                if let Some(report_arc) = &mut self.state.report {
                    let report = Arc::make_mut(report_arc);
                    match patch {
                        SizePatch::AiCache { id, bytes } => {
                            if let Some(g) = report.ai_caches.iter_mut().find(|g| g.id == id) {
                                g.total_bytes = bytes;
                                g.size_pending = false;
                            }
                            report
                                .ai_caches
                                .sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
                        }
                        SizePatch::DevCache { id, bytes } => {
                            if let Some(g) = report.dev_caches.iter_mut().find(|g| g.id == id) {
                                g.total_bytes = bytes;
                                g.size_pending = false;
                            }
                            report
                                .dev_caches
                                .sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
                        }
                        SizePatch::Client { id, bytes } => {
                            if let Some(c) = report.clients.iter_mut().find(|c| c.id == id) {
                                c.total_bytes = bytes;
                                c.size_pending = false;
                            }
                            sort_clients(&mut report.clients);
                        }
                        SizePatch::Done => {
                            report.sizes_ready = true;
                        }
                    }
                    report.recompute_totals();
                }
                self.request_redraw();
            }
            AppEvent::ActionDone {
                summary,
                is_error,
                rescan,
            } => {
                self.state.busy = false;
                self.set_toast(summary, is_error);
                if rescan {
                    self.trigger_scan();
                }
            }
            AppEvent::UpdateChecked { skill_name, result } => {
                self.state.update_checking_for = None;
                match result {
                    Ok(upd) => {
                        let msg = if upd.has_update {
                            format!("检测到 {skill_name} 上游有新版本")
                        } else {
                            format!("{skill_name} 已是最新版本")
                        };
                        self.state.update_result = Some(upd);
                        self.set_toast(msg, false);
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            AppEvent::SmartOriginsFound { skill_name, result } => {
                self.state.discover_busy_for = None;
                match result {
                    Ok(cands) => {
                        if cands.is_empty() {
                            self.set_toast(
                                format!("公共索引中未找到 {skill_name}（可能是本地原创或私有 Skill）"),
                                false,
                            );
                        } else {
                            self.state.discover_for = Some(skill_name);
                            self.state.discover_candidates = cands;
                            self.request_redraw();
                        }
                    }
                    Err(e) => self.set_toast(e, true),
                }
            }
            AppEvent::VersionsLoaded {
                skill_name,
                versions,
            } => {
                if self.state.cached_versions_for.as_deref() == Some(skill_name.as_str()) {
                    self.state.versions_loading = false;
                    self.state.selected_version_id = versions.first().map(|v| v.id.clone());
                    self.state.cached_versions = versions;
                    self.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(r) = &mut self.renderer {
            r.make_idle_purgeable();
            if let Some(at) = r.purgeable_at() {
                event_loop.set_control_flow(ControlFlow::WaitUntil(at));
            } else {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(r) = &mut self.renderer {
                    r.resize();
                }
                self.request_redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                self.state.dark = matches!(theme, WinitTheme::Dark);
                self.sync_renderer_bg();
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m;
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                if self.state.editor.active && !text.is_empty() {
                    self.state.editor.insert_str(&text);
                    self.state.editor_states_dirty = true;
                    self.state
                        .editor
                        .ensure_caret_visible(20.0, self.state.detail_viewport.h - 48.0);
                    self.request_redraw();
                } else if self.state.search_focused && !text.is_empty() {
                    self.state.search_query.push_str(&text);
                    self.state.rebuild_filtered_skills();
                    self.state.refresh_selected_skill_content();
                    self.state.master_scroll_y = 0.0;
                    self.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self
                    .renderer
                    .as_ref()
                    .map(|r| r.scale_factor())
                    .unwrap_or(1.0);
                let x = position.x as f32 / scale;
                let y = position.y as f32 / scale;
                self.state.cursor = (x, y);

                let (pointer, new_action) = match self.hit_test(x, y) {
                    Some(h) if h.clickable => (true, Some(h.action.clone())),
                    _ => (false, None),
                };
                if pointer != self.last_cursor_pointer {
                    self.last_cursor_pointer = pointer;
                    if let Some(w) = &self.window {
                        w.set_cursor(if pointer {
                            CursorIcon::Pointer
                        } else {
                            CursorIcon::Default
                        });
                    }
                }

                // Smart dirty check: ONLY redraw when hover target or hovered code-block actually changes!
                let new_code = self.state.rich_md.hovered_code_index(x, y);
                if new_action != self.last_hover_action || new_code != self.last_hover_code {
                    self.last_hover_action = new_action;
                    self.last_hover_code = new_code;
                    self.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.state.cursor = (-1000.0, -1000.0);
                if self.last_hover_action.is_some() || self.last_hover_code.is_some() {
                    self.last_hover_action = None;
                    self.last_hover_code = None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.handle_click();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.state.confirm_dialog.is_some() {
                    return;
                }
                let scale = self
                    .renderer
                    .as_ref()
                    .map(|r| r.scale_factor())
                    .unwrap_or(1.0);
                let dy = match delta {
                    MouseScrollDelta::PixelDelta(pos) => -(pos.y as f32) / scale,
                    MouseScrollDelta::LineDelta(_, y) => -y * 36.0,
                };
                if dy.abs() <= 0.01 {
                    return;
                }
                let (cx, cy) = self.state.cursor;
                if self.state.master_viewport.contains(cx, cy) {
                    self.state.master_scroll_y = (self.state.master_scroll_y + dy)
                        .clamp(0.0, self.state.master_max_scroll);
                } else if self.state.detail_viewport.contains(cx, cy) {
                    if self.state.editor.active {
                        self.state.editor.scroll_y = (self.state.editor.scroll_y + dy)
                            .clamp(0.0, self.state.detail_max_scroll);
                    } else {
                        self.state.detail_scroll_y = (self.state.detail_scroll_y + dy)
                            .clamp(0.0, self.state.detail_max_scroll);
                    }
                } else if self.state.page_viewport.contains(cx, cy) {
                    self.state.page_scroll_y =
                        (self.state.page_scroll_y + dy).clamp(0.0, self.state.page_max_scroll);
                }
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let cmd = self.modifiers.state().super_key();
                if cmd {
                    if let Key::Character(c) = &event.logical_key {
                        match c.as_str() {
                            "s" | "S" if self.state.editor.active => {
                                self.save_active_editor();
                                return;
                            }
                            "v" | "V" if self.state.editor.active => {
                                self.state.editor.paste_from_clipboard();
                                self.state.editor_states_dirty = true;
                                self.state.editor.ensure_caret_visible(
                                    20.0,
                                    self.state.detail_viewport.h - 48.0,
                                );
                                self.request_redraw();
                                return;
                            }
                            "c" | "C" if self.state.editor.active => {
                                self.state.editor.copy_all_to_clipboard();
                                self.set_toast("已复制整篇 SKILL.md 到剪贴板".to_string(), false);
                                return;
                            }
                            "f" | "F" if !self.state.editor.active => {
                                self.state.page = Page::Skills;
                                self.state.search_focused = true;
                                self.sync_ime();
                                self.request_redraw();
                                return;
                            }
                            "r" | "R" if !self.state.editor.active => {
                                self.trigger_scan();
                                return;
                            }
                            _ => {}
                        }
                    }
                }

                if self.state.search_focused {
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            if !self.state.search_query.is_empty() {
                                self.state.search_query.clear();
                                self.state.rebuild_filtered_skills();
                                self.state.master_scroll_y = 0.0;
                            } else {
                                self.state.search_focused = false;
                                self.sync_ime();
                            }
                        }
                        Key::Named(NamedKey::Enter) => {
                            if let Some(first) = self.state.first_filtered_skill_name() {
                                self.state.selected_skill_name = Some(first);
                                self.state.refresh_selected_skill_content();
                            }
                            self.state.search_focused = false;
                            self.sync_ime();
                        }
                        Key::Named(NamedKey::Backspace) => {
                            self.state.search_query.pop();
                            self.state.rebuild_filtered_skills();
                            self.state.refresh_selected_skill_content();
                            self.state.master_scroll_y = 0.0;
                        }
                        Key::Named(NamedKey::Space) => {
                            self.state.search_query.push(' ');
                            self.state.rebuild_filtered_skills();
                            self.state.refresh_selected_skill_content();
                            self.state.master_scroll_y = 0.0;
                        }
                        _ => {
                            if !cmd {
                                if let Some(txt) = &event.text {
                                    if !txt.chars().all(|c| c.is_control()) {
                                        self.state.search_query.push_str(txt);
                                        self.state.rebuild_filtered_skills();
                                        self.state.refresh_selected_skill_content();
                                        self.state.master_scroll_y = 0.0;
                                    }
                                }
                            }
                        }
                    }
                    self.request_redraw();
                    return;
                }

                if self.state.editor.active {
                    let mut text_changed = false;
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.state.editor.close();
                            self.sync_ime();
                        }
                        Key::Named(NamedKey::Enter) => {
                            self.state.editor.insert_newline();
                            text_changed = true;
                        }
                        Key::Named(NamedKey::Backspace) => {
                            self.state.editor.backspace();
                            text_changed = true;
                        }
                        Key::Named(NamedKey::Delete) => {
                            self.state.editor.delete_forward();
                            text_changed = true;
                        }
                        Key::Named(NamedKey::Tab) => {
                            self.state.editor.insert_str("  ");
                            text_changed = true;
                        }
                        Key::Named(NamedKey::Space) => {
                            self.state.editor.insert_str(" ");
                            text_changed = true;
                        }
                        Key::Named(NamedKey::ArrowLeft) => self.state.editor.move_left(),
                        Key::Named(NamedKey::ArrowRight) => self.state.editor.move_right(),
                        Key::Named(NamedKey::ArrowUp) => self.state.editor.move_up(),
                        Key::Named(NamedKey::ArrowDown) => self.state.editor.move_down(),
                        Key::Named(NamedKey::Home) => self.state.editor.move_home(),
                        Key::Named(NamedKey::End) => self.state.editor.move_end(),
                        _ => {
                            if !cmd {
                                if let Some(txt) = &event.text {
                                    if !txt.chars().all(|c| c.is_control()) {
                                        self.state.editor.insert_str(txt);
                                        text_changed = true;
                                    }
                                }
                            }
                        }
                    }
                    if text_changed {
                        self.state.editor_states_dirty = true;
                    }
                    self.state
                        .editor
                        .ensure_caret_visible(20.0, (self.state.detail_viewport.h - 48.0).max(80.0));
                    self.request_redraw();
                    return;
                }

                if let Key::Named(NamedKey::Escape) = event.logical_key {
                    if self.state.confirm_dialog.is_some() {
                        self.state.confirm_dialog = None;
                        self.request_redraw();
                    } else if self.state.page == Page::Skills
                        && self.state.selected_container_id.is_some()
                    {
                        self.state.selected_container_id = None;
                        self.state.selected_skill_dir = None;
                        self.state.search_query.clear();
                        self.state.diff_target_label = None;
                        self.state.diff_lines.clear();
                        self.state.page_scroll_y = 0.0;
                        self.state.rebuild_filtered_skills();
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                if let Some(r) = &mut self.renderer {
                    r.set_foreground(focused);
                }
            }
            WindowEvent::Occluded(occluded) => {
                if let Some(r) = &mut self.renderer {
                    r.set_occluded(occluded);
                }
                if !occluded {
                    self.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let mut new_hits = Vec::new();
                if let Some(renderer) = &mut self.renderer {
                    let state = &mut self.state;
                    let icons = &mut self.icons;
                    renderer.draw(|frame| {
                        new_hits = render_app(frame, state, icons);
                    });
                }
                self.hits = new_hits;
            }
            _ => {}
        }
    }
}

fn save_argb_png(path: &str, width: u32, height: u32, pixels: &[u32]) {
    let file = std::fs::File::create(path).expect("create preview png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for &p in pixels {
        rgba.push(((p >> 16) & 0xff) as u8);
        rgba.push(((p >> 8) & 0xff) as u8);
        rgba.push((p & 0xff) as u8);
        rgba.push(255);
    }
    writer.write_image_data(&rgba).expect("write png");
}

fn render_preview_if_requested() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(pos) = args.iter().position(|a| a == "--preview") else {
        return false;
    };
    let out_dir = args.get(pos + 1).map(String::as_str).unwrap_or("/tmp");
    let dark = args.iter().any(|a| a == "--dark");
    let _ = std::fs::create_dir_all(out_dir);

    let mut report = run_fast_scan();
    report.sizes_ready = true;
    report.recompute_totals();

    let mut state = AppState::new(dark);
    state.apply_fresh_report(report);
    let mut icons = IconAtlas::new();
    let theme = Theme::for_mode(dark);
    let mut renderer =
        Renderer::offscreen(1120.0, 720.0, 2.0, theme.canvas, None, None).expect("offscreen");

    let first_project_id = state
        .report
        .as_ref()
        .and_then(|r| {
            r.skill_containers
                .iter()
                .find(|c| c.kind == crate::model::ContainerKind::Project)
                .map(|c| c.id.clone())
        });
    let multi_project_skill = state.report.as_ref().and_then(|r| {
        r.skill_containers
            .iter()
            .filter(|c| c.kind == crate::model::ContainerKind::Project)
            .find_map(|c| {
                c.skills.iter().find_map(|s| {
                    r.skill_families
                        .iter()
                        .find(|f| {
                            f.name.eq_ignore_ascii_case(&s.name)
                                && matches!(f.status, DriftStatus::ProjectMulti { .. })
                        })
                        .map(|_| (c.id.clone(), s.name.clone(), s.dir.clone()))
                })
            })
    });

    // 1. Level 1 Directory overview
    state.page = Page::Skills;
    state.selected_container_id = None;
    state.search_query.clear();
    state.page_scroll_y = 0.0;
    renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = renderer.image() {
        save_argb_png(&format!("{out_dir}/level1_dirs.png"), img.width, img.height, &img.pixels);
    }

    // 2. Level 2 Inside Project container (Reader)
    if let Some(pid) = first_project_id {
        state.open_container(pid);
        state.detail_tab = DetailTab::Read;
        renderer.draw(|frame| {
            let _ = render_app(frame, &mut state, &mut icons);
        });
        if let Some(img) = renderer.image() {
            save_argb_png(&format!("{out_dir}/level2_project.png"), img.width, img.height, &img.pixels);
        }
    }

    // 3. Level 2 Project-Only Multi-Project Sharing (Sync tab)
    if let Some((cid, sname, sdir)) = multi_project_skill {
        state.open_container(cid);
        state.selected_skill_name = Some(sname);
        state.selected_skill_dir = Some(sdir);
        state.refresh_selected_skill_content();
        state.detail_tab = DetailTab::Sync;
        state.detail_scroll_y = 0.0;
        renderer.draw(|frame| {
            let _ = render_app(frame, &mut state, &mut icons);
        });
        if let Some(img) = renderer.image() {
            save_argb_png(&format!("{out_dir}/level2_project_share.png"), img.width, img.height, &img.pixels);
        }
    }

    // 4. Updated Guide & Drift Radar
    state.page = Page::Guide;
    state.page_scroll_y = 0.0;
    renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = renderer.image() {
        save_argb_png(&format!("{out_dir}/studio_guide.png"), img.width, img.height, &img.pixels);
    }
    true
}

fn showcase_dev_bytes(id: &str) -> u64 {
    match id {
        "dev-xcode" => 6_442_450_944,     // 6.0 GB
        "dev-pnpm" => 4_509_715_660,      // 4.2 GB
        "dev-bun" => 3_113_851_289,       // 2.9 GB
        "dev-npm" => 1_932_735_283,       // 1.8 GB
        "dev-homebrew" => 1_395_864_371,  // 1.3 GB
        "dev-browser" => 1_181_116_006,   // 1.1 GB
        "dev-go" => 981_467_136,          // 936 MB
        "dev-python" => 602_931_200,      // 575 MB
        "dev-rust" => 429_916_160,        // 410 MB
        "dev-yarn" => 268_435_456,        // 256 MB
        _ => 191_889_408,                 // 183 MB
    }
}

fn showcase_ai_bytes(id: &str) -> u64 {
    match id {
        "cursor" => 1_932_735_283,
        "antigravity" => 880_803_840,
        "claude" => 650_117_120,
        "windsurf" => 566_231_040,
        "codex" => 325_058_560,
        "opencode" => 188_743_680,
        _ => 125_829_120,
    }
}

fn render_showcase_if_requested() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(pos) = args.iter().position(|a| a == "--showcase") else {
        return false;
    };
    let out_dir = args.get(pos + 1).map(String::as_str).unwrap_or("/tmp");
    let _ = std::fs::create_dir_all(out_dir);

    let mut report = run_fast_scan();
    for g in &mut report.dev_caches {
        g.total_bytes = showcase_dev_bytes(&g.id);
        g.size_pending = false;
    }
    report
        .dev_caches
        .sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    for g in &mut report.ai_caches {
        g.total_bytes = showcase_ai_bytes(&g.id);
        g.size_pending = false;
    }
    report
        .ai_caches
        .sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    for (idx, c) in report.clients.iter_mut().enumerate() {
        c.total_bytes = match idx {
            0 => 1_503_238_553,
            1 => 922_746_880,
            2 => 641_728_512,
            3 => 419_430_400,
            _ => 214_958_080,
        };
        c.size_pending = false;
    }
    sort_clients(&mut report.clients);
    report.sizes_ready = true;
    report.recompute_totals();

    let mut icons = IconAtlas::new();

    // Light renderer (2240x1440 Retina)
    let light_theme = Theme::for_mode(false);
    let mut light_renderer =
        Renderer::offscreen(1120.0, 720.0, 2.0, light_theme.canvas, None, None)
            .expect("offscreen light");
    let mut state = AppState::new(false);
    state.apply_fresh_report(report.clone());

    let shared_harness = report
        .skill_containers
        .iter()
        .filter(|c| c.kind == crate::model::ContainerKind::Harness)
        .max_by_key(|c| c.skills.len())
        .map(|c| c.id.clone());

    // 0. Level-1 Skills Overview (Global Harnesses + Project Directories)
    state.page = Page::Skills;
    state.selected_container_id = None;
    state.page_scroll_y = 0.0;
    light_renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = light_renderer.image() {
        save_argb_png(
            &format!("{out_dir}/raw-overview.png"),
            img.width,
            img.height,
            &img.pixels,
        );
    }

    // 1. Hero Home: Skills Studio (Container opened + rich skill Reader)
    state.page = Page::Skills;
    if let Some(cid) = shared_harness {
        state.open_container(cid);
    }
    if let Some(c) = state.selected_container().cloned() {
        if let Some(s) = c
            .skills
            .iter()
            .find(|s| s.name == "react-best-practices")
            .or_else(|| c.skills.first())
        {
            state.selected_skill_name = Some(s.name.clone());
            state.selected_skill_dir = Some(s.dir.clone());
        }
    }
    state.refresh_selected_skill_content();
    state.detail_tab = DetailTab::Read;
    state.detail_scroll_y = 0.0;
    light_renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = light_renderer.image() {
        save_argb_png(&format!("{out_dir}/raw-home.png"), img.width, img.height, &img.pixels);
    }

    // 2. Skills Sync & Convergence matrix
    state.detail_tab = DetailTab::Sync;
    state.detail_scroll_y = 0.0;
    light_renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = light_renderer.image() {
        save_argb_png(
            &format!("{out_dir}/raw-skills-sync.png"),
            img.width,
            img.height,
            &img.pixels,
        );
    }

    // 3. Diagnostics / Drift Radar
    state.page = Page::Guide;
    state.page_scroll_y = 0.0;
    light_renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = light_renderer.image() {
        save_argb_png(
            &format!("{out_dir}/raw-diagnostics.png"),
            img.width,
            img.height,
            &img.pixels,
        );
    }

    // 4. Space Maintenance (Dev Cache with official brand icons + active selection)
    state.page = Page::Maintenance;
    state.maint_tab = MaintenanceTab::DevCache;
    state.page_scroll_y = 0.0;
    state.selected_dev_caches.insert("dev-pnpm".to_string());
    state.selected_dev_caches.insert("dev-bun".to_string());
    light_renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    if let Some(img) = light_renderer.image() {
        save_argb_png(&format!("{out_dir}/raw-space.png"), img.width, img.height, &img.pixels);
    }

    // 5. Dark Mode MCP Hub
    let dark_theme = Theme::for_mode(true);
    let mut dark_renderer =
        Renderer::offscreen(1120.0, 720.0, 2.0, dark_theme.canvas, None, None)
            .expect("offscreen dark");
    let mut dark_state = AppState::new(true);
    dark_state.apply_fresh_report(report);
    dark_state.page = Page::Mcp;
    dark_state.selected_mcp_name = dark_state
        .report
        .as_ref()
        .and_then(|r| {
            r.mcp_families
                .iter()
                .find(|m| m.server_name == "postgres" || m.has_drift)
                .or_else(|| r.mcp_families.first())
                .map(|m| m.server_name.clone())
        });
    dark_renderer.draw(|frame| {
        let _ = render_app(frame, &mut dark_state, &mut icons);
    });
    if let Some(img) = dark_renderer.image() {
        save_argb_png(
            &format!("{out_dir}/raw-mcp-dark.png"),
            img.width,
            img.height,
            &img.pixels,
        );
    }

    true
}

fn run_bench_if_requested() -> bool {
    if !std::env::args().any(|a| a == "--bench") {
        return false;
    }
    let t0 = std::time::Instant::now();
    let mut report = run_fast_scan();
    let scan_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let skill_count = report.skill_families.len();
    let mcp_count = report.mcp_families.len();
    report.sizes_ready = true;
    report.recompute_totals();

    let mut state = AppState::new(false);
    state.apply_fresh_report(report);
    let mut icons = IconAtlas::new();
    let theme = Theme::for_mode(false);
    let mut renderer =
        Renderer::offscreen(1120.0, 720.0, 2.0, theme.canvas, None, None).expect("offscreen");

    // Warm first frame (loads fonts & icons)
    let wf = std::time::Instant::now();
    renderer.draw(|frame| {
        let _ = render_app(frame, &mut state, &mut icons);
    });
    let first_frame_ms = wf.elapsed().as_secs_f64() * 1000.0;

    // Benchmark 60 scrolling frames across Skills (Rich MD), Sync, MCP, Guide
    let mut times_ms = Vec::with_capacity(60);
    for i in 0..60 {
        state.page = match i % 4 {
            0 => {
                state.detail_tab = DetailTab::Read;
                state.detail_scroll_y = (i as f32 * 8.0) % 240.0;
                Page::Skills
            }
            1 => {
                state.detail_tab = DetailTab::Sync;
                Page::Skills
            }
            2 => Page::Mcp,
            _ => Page::Guide,
        };
        let ft = std::time::Instant::now();
        renderer.draw(|frame| {
            let _ = render_app(frame, &mut state, &mut icons);
        });
        times_ms.push(ft.elapsed().as_secs_f64() * 1000.0);
    }
    times_ms.sort_by(|a, b| a.total_cmp(b));
    let avg = times_ms.iter().sum::<f64>() / times_ms.len() as f64;
    let p95 = times_ms[(times_ms.len() * 95 / 100).min(times_ms.len() - 1)];
    println!(
        "BENCH: fast_scan={scan_ms:.1}ms ({skill_count} skills, {mcp_count} mcps) | first_frame={first_frame_ms:.1}ms | steady_60f avg={avg:.2}ms p95={p95:.2}ms (2240x1440 Retina)"
    );
    true
}

fn main() {
    set_cjk_language(Some("zh-cn"));
    if run_bench_if_requested() || render_preview_if_requested() || render_showcase_if_requested() {
        return;
    }
    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .expect("failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Wait);

    let proxy = event_loop.create_proxy();
    let mut app = VibecleanApp::new(proxy);
    event_loop.run_app(&mut app).expect("event loop failed");
}
