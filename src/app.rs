use std::path::PathBuf;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyBinding, PathPromptOptions, Subscription,
    Window, actions, div, prelude::*,
};

use crate::config::{AppConfig, normalize_display_path};
use crate::git::branches::{
    Branch, checkout_branch, create_branch, delete_local_branch, list_branches, rename_branch,
    sanitize_branch_name,
};
use crate::git::client::{GitError, validate_repository};
use crate::git::commit::{CommitOptions, create_commit, undo_last_commit};
use crate::git::diff::{DiffScope, get_commit_file_diff, get_working_diff};
use crate::git::log::{get_commit_changed_files, get_commits};
use crate::git::remote::{
    add_remote, clone_repository, default_remote, fetch, init_repository, list_remotes, pull, push,
    set_upstream,
};
use crate::git::staging::{discard_file_changes, stage_all, stage_file, unstage_all, unstage_file};
use crate::git::status::{FileStatusEntry, get_status};
use crate::state::{
    ActiveModal, Banner, RepoSnapshot, RepositoryState, SelectedWorkingFile, SidebarTab,
};
use crate::ui::components::text_input::{TextInput, TextInputEvent, bind_text_input_keys};
use crate::ui::layout::render_layout;
use crate::updater::{
    UpdateInfo, check_for_update, download_and_launch_installer, is_managed_install,
};

const DEFAULT_COMMIT_LIMIT: usize = 200;

actions!(
    gitfast_app,
    [
        RefreshRepo,
        SwitchChangesTab,
        SwitchHistoryTab,
        OpenRepoPicker,
        OpenBranchPicker,
        CommitShortcut,
        DismissOverlay,
    ]
);

/// Register all global and input keybindings for `gitfast`.
pub fn bind_app_keys(cx: &mut App) {
    bind_text_input_keys(cx);
    cx.bind_keys([
        KeyBinding::new("escape", DismissOverlay, Some("GitFastApp")),
        KeyBinding::new("f5", RefreshRepo, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-r", RefreshRepo, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-1", SwitchChangesTab, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-2", SwitchHistoryTab, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-o", OpenRepoPicker, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-b", OpenBranchPicker, Some("GitFastApp")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-enter", CommitShortcut, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-r", RefreshRepo, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-1", SwitchChangesTab, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-2", SwitchHistoryTab, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-o", OpenRepoPicker, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-b", OpenBranchPicker, Some("GitFastApp")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-enter", CommitShortcut, Some("GitFastApp")),
    ]);
}

/// Root GPUI view and async task coordinator for `gitfast`.
pub struct GitFastApp {
    pub focus_handle: FocusHandle,
    pub config: AppConfig,
    pub repo: Option<RepositoryState>,
    pub active_tab: SidebarTab,
    pub modal: ActiveModal,
    pub banner: Option<Banner>,
    pub busy: Option<String>,
    pub commit_summary: Entity<TextInput>,
    pub commit_description: Entity<TextInput>,
    pub modal_primary_input: Entity<TextInput>,
    pub modal_secondary_input: Entity<TextInput>,
    pub branch_filter_input: Entity<TextInput>,
    refresh_generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl GitFastApp {
    pub fn new(initial_repo: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let config = AppConfig::load();
        let focus_handle = cx.focus_handle();

        let commit_summary = cx.new(|cx| TextInput::new("Summary (required)", cx));
        let commit_description =
            cx.new(|cx| TextInput::new("Description (optional)", cx).multiline());
        let modal_primary_input = cx.new(|cx| TextInput::new("", cx));
        let modal_secondary_input = cx.new(|cx| TextInput::new("", cx));
        let branch_filter_input = cx.new(|cx| TextInput::new("Filter branches…", cx));

        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe(&commit_summary, |this, _, event, cx| match event {
                TextInputEvent::Change => cx.notify(),
                TextInputEvent::Submit => this.submit_commit(cx),
            }),
        );
        subscriptions.push(cx.subscribe(&branch_filter_input, |_this, _, _event, cx| {
            cx.notify();
        }));
        subscriptions.push(
            cx.subscribe(&modal_primary_input, |this, _, event, cx| match event {
                TextInputEvent::Change => cx.notify(),
                TextInputEvent::Submit => this.handle_modal_submit(cx),
            }),
        );
        subscriptions.push(cx.subscribe(
            &modal_secondary_input,
            |this, _, event, cx| match event {
                TextInputEvent::Change => cx.notify(),
                TextInputEvent::Submit => this.handle_modal_submit(cx),
            },
        ));

        let startup_path = initial_repo.or_else(|| config.active_repository.clone());

        let mut app = Self {
            focus_handle,
            config,
            repo: None,
            active_tab: SidebarTab::Changes,
            modal: ActiveModal::None,
            banner: None,
            busy: None,
            commit_summary,
            commit_description,
            modal_primary_input,
            modal_secondary_input,
            branch_filter_input,
            refresh_generation: 0,
            _subscriptions: subscriptions,
        };

        if let Some(path) = startup_path {
            app.open_repository(path, cx);
        }

        if is_managed_install() {
            app.check_for_updates_background(cx);
        }

        app
    }

    fn check_for_updates_background(&mut self, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg.spawn(async move { check_for_update() }).await;
            if let Ok(Some(info)) = res {
                let _ = this.update(cx, |this, cx| {
                    if this.modal == ActiveModal::None {
                        this.modal = ActiveModal::UpdateAvailable(info);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn install_available_update(&mut self, info: UpdateInfo, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.close_modal(cx);
        self.busy = Some(format!("Downloading gitfast v{}…", info.version));
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { download_and_launch_installer(&info) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(()) => {
                        // Exit gitfast cleanly so the setup wizard can replace the binary and relaunch.
                        cx.quit();
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn set_error_banner(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.banner = Some(Banner::Error(msg.into()));
        cx.notify();
    }

    pub fn set_info_banner(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.banner = Some(Banner::Info(msg.into()));
        cx.notify();
    }

    pub fn clear_banner(&mut self, cx: &mut Context<Self>) {
        self.banner = None;
        cx.notify();
    }

    pub fn set_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        if tab == SidebarTab::History
            && let Some(repo) = &self.repo
            && let Some(sha) = repo.selected_commit_sha.clone()
            && repo.selected_commit_changeset.is_none()
        {
            self.load_commit_details(sha, cx);
        } else if tab == SidebarTab::Changes
            && let Some(repo) = &self.repo
            && let Some(sel) = repo.selected_file.clone()
            && repo.working_diff.is_none()
        {
            self.load_working_diff(sel.path, sel.scope, false, cx);
        }
        cx.notify();
    }

    pub fn open_modal(&mut self, modal: ActiveModal, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = modal.clone();
        match modal {
            ActiveModal::BranchPicker => {
                self.branch_filter_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
            }
            ActiveModal::OpenRepository => {
                self.modal_primary_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
            }
            ActiveModal::CloneRepository => {
                self.modal_primary_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
                self.modal_secondary_input.update(cx, |i, cx| i.clear(cx));
            }
            ActiveModal::CreateRepository => {
                self.modal_primary_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
                self.modal_secondary_input
                    .update(cx, |i, cx| i.set_text("main", cx));
            }
            ActiveModal::CreateBranch => {
                self.modal_primary_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
            }
            ActiveModal::RenameBranch { old_name } => {
                self.modal_primary_input.update(cx, |i, cx| {
                    i.set_text(old_name, cx);
                    i.focus(window, cx);
                });
            }
            ActiveModal::AddRemote => {
                self.modal_primary_input
                    .update(cx, |i, cx| i.set_text("origin", cx));
                self.modal_secondary_input.update(cx, |i, cx| {
                    i.clear(cx);
                    i.focus(window, cx);
                });
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = ActiveModal::None;
        cx.notify();
    }

    fn handle_modal_submit(&mut self, cx: &mut Context<Self>) {
        match self.modal.clone() {
            ActiveModal::OpenRepository => self.submit_open_repo_modal(cx),
            ActiveModal::CloneRepository => self.submit_clone_repo_modal(cx),
            ActiveModal::CreateRepository => self.submit_create_repo_modal(cx),
            ActiveModal::CreateBranch => self.submit_create_branch_modal(cx),
            ActiveModal::RenameBranch { old_name } => self.submit_rename_branch_modal(old_name, cx),
            ActiveModal::AddRemote => self.submit_add_remote_modal(cx),
            _ => {}
        }
    }

    /// Open and validate a local Git repository off the UI thread.
    pub fn open_repository(&mut self, raw_path: PathBuf, cx: &mut Context<Self>) {
        let path = normalize_display_path(&raw_path);
        self.repo = Some(RepositoryState::from_path(path.clone()));
        self.banner = None;
        self.busy = Some("Opening repository…".to_string());
        self.refresh_generation += 1;
        let generation = self.refresh_generation;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg.spawn(async move { load_repo_snapshot(path) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.refresh_generation != generation {
                    return;
                }
                this.busy = None;
                match result {
                    Ok(snapshot) => {
                        let canonical = normalize_display_path(&snapshot.path);
                        this.config.add_or_touch_repository(canonical.clone());
                        let _ = this.config.save();

                        let mut repo_state = RepositoryState::from_path(canonical);
                        repo_state.apply_snapshot(snapshot);
                        let sel_file = repo_state.selected_file.clone();
                        let sel_sha = repo_state.selected_commit_sha.clone();
                        this.repo = Some(repo_state);

                        if this.active_tab == SidebarTab::Changes {
                            if let Some(sel) = sel_file {
                                this.load_working_diff(sel.path, sel.scope, false, cx);
                            }
                        } else if let Some(sha) = sel_sha {
                            this.load_commit_details(sha, cx);
                        }
                    }
                    Err(err) => {
                        if let Some(repo) = &mut this.repo {
                            repo.unavailable_reason = Some(err.to_string());
                        }
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_recent_repo(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.config.remove_repository(&path);
        let _ = self.config.save();
        if self.repo.as_ref().is_some_and(|r| r.path == path) {
            if let Some(next) = self.config.active_repository.clone() {
                self.open_repository(next, cx);
            } else {
                self.repo = None;
            }
        }
        cx.notify();
    }

    /// Refresh status, branches, remotes, and commit history off the UI thread.
    pub fn refresh_active_repo(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };

        self.refresh_generation += 1;
        let generation = self.refresh_generation;
        let bg = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let result = bg.spawn(async move { load_repo_snapshot(path) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.refresh_generation != generation {
                    return;
                }
                match result {
                    Ok(snapshot) => {
                        if let Some(repo) = &mut this.repo {
                            repo.apply_snapshot(snapshot);
                            let sel_file = repo.selected_file.clone();
                            let sel_sha = repo.selected_commit_sha.clone();
                            let active_tab = this.active_tab;
                            if active_tab == SidebarTab::Changes {
                                if let Some(sel) = sel_file {
                                    this.load_working_diff(sel.path, sel.scope, false, cx);
                                }
                            } else if let Some(sha) = sel_sha {
                                this.load_commit_details(sha, cx);
                            }
                        }
                    }
                    Err(err) => {
                        if let Some(repo) = &mut this.repo {
                            repo.unavailable_reason = Some(err.to_string());
                        }
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_working_file(&mut self, path: String, scope: DiffScope, cx: &mut Context<Self>) {
        if let Some(repo) = &mut self.repo {
            repo.selected_file = Some(SelectedWorkingFile {
                path: path.clone(),
                scope,
            });
            repo.working_diff = None;
        }
        self.load_working_diff(path, scope, false, cx);
    }

    pub fn load_working_diff(
        &mut self,
        path: String,
        scope: DiffScope,
        force_large: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = &mut self.repo else {
            return;
        };
        let Some(entry) = repo.status.files.iter().find(|f| f.path == path).cloned() else {
            repo.working_diff = None;
            repo.loading_diff = false;
            cx.notify();
            return;
        };

        let repo_path = repo.path.clone();
        let is_unborn = repo.status.is_unborn_head;
        repo.loading_diff = true;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    get_working_diff(&repo_path, &entry, scope, is_unborn, force_large)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                if let Some(repo) = &mut this.repo {
                    let matches_current = repo
                        .selected_file
                        .as_ref()
                        .is_some_and(|s| s.path == path && s.scope == scope);
                    if !matches_current {
                        return;
                    }
                    repo.loading_diff = false;
                    match res {
                        Ok(diff) => repo.working_diff = Some(diff),
                        Err(err) => {
                            repo.working_diff = None;
                            this.banner = Some(Banner::Error(err.to_string()));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_commit(&mut self, sha: String, cx: &mut Context<Self>) {
        if let Some(repo) = &mut self.repo {
            repo.selected_commit_sha = Some(sha.clone());
            repo.selected_commit_changeset = None;
            repo.selected_commit_file = None;
            repo.commit_file_diff = None;
        }
        self.load_commit_details(sha, cx);
    }

    fn load_commit_details(&mut self, sha: String, cx: &mut Context<Self>) {
        let Some(repo) = &mut self.repo else {
            return;
        };
        let repo_path = repo.path.clone();
        repo.loading_commit_details = true;
        cx.notify();

        let bg = cx.background_executor().clone();
        let sha_bg = sha.clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { get_commit_changed_files(&repo_path, &sha_bg) })
                .await;

            let _ = this.update(cx, |this, cx| {
                if let Some(repo) = &mut this.repo {
                    if repo.selected_commit_sha.as_deref() != Some(sha.as_str()) {
                        return;
                    }
                    repo.loading_commit_details = false;
                    match res {
                        Ok(changeset) => {
                            let first_file = changeset
                                .files
                                .first()
                                .map(|f| (f.path.clone(), f.old_path.clone()));
                            repo.selected_commit_changeset = Some(changeset);
                            if let Some((path, old_path)) = first_file {
                                repo.selected_commit_file = Some(path.clone());
                                this.load_commit_diff(sha, path, old_path, false, cx);
                            }
                        }
                        Err(err) => {
                            this.banner = Some(Banner::Error(err.to_string()));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_commit_file(
        &mut self,
        sha: String,
        path: String,
        old_path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(repo) = &mut self.repo {
            repo.selected_commit_file = Some(path.clone());
            repo.commit_file_diff = None;
        }
        self.load_commit_diff(sha, path, old_path, false, cx);
    }

    pub fn load_commit_diff(
        &mut self,
        sha: String,
        path: String,
        old_path: Option<String>,
        force_large: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = &mut self.repo else {
            return;
        };
        let repo_path = repo.path.clone();
        repo.loading_commit_details = true;
        cx.notify();

        let bg = cx.background_executor().clone();
        let sha_bg = sha.clone();
        let path_bg = path.clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    get_commit_file_diff(
                        &repo_path,
                        &sha_bg,
                        &path_bg,
                        old_path.as_deref(),
                        force_large,
                    )
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                if let Some(repo) = &mut this.repo {
                    if repo.selected_commit_sha.as_deref() != Some(sha.as_str())
                        || repo.selected_commit_file.as_deref() != Some(path.as_str())
                    {
                        return;
                    }
                    repo.loading_commit_details = false;
                    match res {
                        Ok(diff) => repo.commit_file_diff = Some(diff),
                        Err(err) => {
                            this.banner = Some(Banner::Error(err.to_string()));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stage_single_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        self.run_repo_mutation("Staging file…", None, cx, move || {
            stage_file(&repo_path, &path)
        });
    }

    pub fn unstage_single_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let repo_path = repo.path.clone();
        let unborn = repo.status.is_unborn_head;
        self.run_repo_mutation("Unstaging file…", None, cx, move || {
            unstage_file(&repo_path, &path, unborn)
        });
    }

    pub fn stage_all_files(&mut self, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        self.run_repo_mutation("Staging all changes…", None, cx, move || {
            stage_all(&repo_path)
        });
    }

    pub fn unstage_all_files(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let repo_path = repo.path.clone();
        let unborn = repo.status.is_unborn_head;
        self.run_repo_mutation("Unstaging all changes…", None, cx, move || {
            unstage_all(&repo_path, unborn)
        });
    }

    pub fn discard_file(&mut self, entry: FileStatusEntry, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let label = format!("Discarded changes in {}", entry.path);
        self.run_repo_mutation("Discarding changes…", Some(label), cx, move || {
            discard_file_changes(&repo_path, &entry)
        });
    }

    pub fn submit_commit(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        let summary = self.commit_summary.read(cx).text().trim().to_string();
        let description = self.commit_description.read(cx).text().to_string();
        if summary.is_empty() {
            self.set_error_banner("Enter a commit summary before committing.", cx);
            return;
        }
        if repo.status.staged_files().is_empty() && !repo.commit_amend {
            self.set_error_banner("Stage at least one file before committing.", cx);
            return;
        }

        let repo_path = repo.path.clone();
        let opts = CommitOptions {
            amend: repo.commit_amend,
            no_verify: repo.commit_no_verify,
            sign_off: repo.commit_sign_off,
            allow_empty: false,
        };
        let summary_clone = summary.clone();

        self.busy = Some("Creating commit…".to_string());
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { create_commit(&repo_path, &summary, &description, &opts) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(sha) => {
                        let short = &sha[..sha.len().min(7)];
                        this.commit_summary.update(cx, |i, cx| i.clear(cx));
                        this.commit_description.update(cx, |i, cx| i.clear(cx));
                        if let Some(repo) = &mut this.repo {
                            repo.commit_amend = false;
                            repo.last_committed = Some((sha.clone(), summary_clone));
                        }
                        this.banner = Some(Banner::Info(format!("Created commit {short}")));
                        this.refresh_active_repo(cx);
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn undo_latest_commit(&mut self, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some("Undoing latest commit…".to_string());
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg.spawn(async move { undo_last_commit(&repo_path) }).await;

            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(undone) => {
                        // Restore the undone commit's summary and body into the composer inputs.
                        this.commit_summary
                            .update(cx, |i, cx| i.set_text(undone.summary.clone(), cx));
                        this.commit_description
                            .update(cx, |i, cx| i.set_text(undone.body.clone(), cx));
                        this.banner = Some(Banner::Info(format!(
                            "Undid commit {} (changes preserved in working tree)",
                            undone.short_sha
                        )));
                        this.refresh_active_repo(cx);
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn switch_to_branch(&mut self, branch: Branch, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let label = format!("Switched to branch {}", branch.name_without_remote);
        self.run_repo_mutation("Switching branch…", Some(label), cx, move || {
            checkout_branch(&repo_path, &branch)
        });
    }

    pub fn delete_branch(&mut self, branch_name: String, force: bool, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let label = format!("Deleted branch {branch_name}");
        self.run_repo_mutation("Deleting branch…", Some(label), cx, move || {
            delete_local_branch(&repo_path, &branch_name, force)
        });
    }

    pub fn trigger_fetch(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let Some(remote) = default_remote(&repo.remotes).cloned() else {
            self.set_error_banner("No remote configured for this repository.", cx);
            return;
        };
        let repo_path = repo.path.clone();
        let remote_name = remote.name.clone();
        self.run_repo_mutation(
            format!("Fetching {remote_name}…"),
            Some(format!("Fetched {remote_name}")),
            cx,
            move || fetch(&repo_path, &remote.name),
        );
    }

    pub fn trigger_pull(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let Some(remote) = default_remote(&repo.remotes).cloned() else {
            self.set_error_banner("No remote configured for this repository.", cx);
            return;
        };
        let repo_path = repo.path.clone();
        let remote_name = remote.name.clone();
        self.run_repo_mutation(
            format!("Pulling from {remote_name}…"),
            Some(format!("Pulled latest changes from {remote_name}")),
            cx,
            move || pull(&repo_path, &remote.name),
        );
    }

    pub fn trigger_push(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let Some(remote) = default_remote(&repo.remotes).cloned() else {
            self.set_error_banner("No remote configured for this repository.", cx);
            return;
        };
        let Some(branch) = repo.status.current_branch.clone() else {
            self.set_error_banner("Cannot push from a detached HEAD.", cx);
            return;
        };
        let repo_path = repo.path.clone();
        let has_upstream = repo.status.current_upstream.is_some();
        let remote_name = remote.name.clone();
        let branch_label = branch.clone();

        self.run_repo_mutation(
            format!("Pushing {branch_label} to {remote_name}…"),
            Some(format!("Pushed {branch_label} to {remote_name}")),
            cx,
            move || push(&repo_path, &remote.name, &branch, has_upstream, false),
        );
    }

    pub fn browse_folder_into_primary(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Repository Folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| {
                    this.modal_primary_input
                        .update(cx, |i, cx| i.set_text(first.display().to_string(), cx));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn browse_folder_into_secondary(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Destination Folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| {
                    this.modal_secondary_input
                        .update(cx, |i, cx| i.set_text(first.display().to_string(), cx));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn submit_open_repo_modal(&mut self, cx: &mut Context<Self>) {
        let path_str = self.modal_primary_input.read(cx).text().trim().to_string();
        if path_str.is_empty() {
            self.set_error_banner("Enter or browse for a local repository path.", cx);
            return;
        }
        self.close_modal(cx);
        self.open_repository(PathBuf::from(path_str), cx);
    }

    pub fn submit_clone_repo_modal(&mut self, cx: &mut Context<Self>) {
        let url = self.modal_primary_input.read(cx).text().trim().to_string();
        let dest = self
            .modal_secondary_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        if url.is_empty() || dest.is_empty() {
            self.set_error_banner("Provide both a repository URL and destination path.", cx);
            return;
        }

        let dest_path = PathBuf::from(dest);
        let open_after = dest_path.clone();
        self.close_modal(cx);
        self.busy = Some("Cloning repository…".to_string());
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { clone_repository(&url, &dest_path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(()) => {
                        this.open_repository(open_after, cx);
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn submit_create_repo_modal(&mut self, cx: &mut Context<Self>) {
        let path_str = self.modal_primary_input.read(cx).text().trim().to_string();
        let branch = self
            .modal_secondary_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        if path_str.is_empty() {
            self.set_error_banner("Provide a directory path for the new repository.", cx);
            return;
        }

        let target = PathBuf::from(path_str);
        let open_after = target.clone();
        let initial_branch = if branch.is_empty() {
            None
        } else {
            Some(branch)
        };
        self.close_modal(cx);
        self.busy = Some("Creating repository…".to_string());
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { init_repository(&target, initial_branch.as_deref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(()) => {
                        this.open_repository(open_after, cx);
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn submit_create_branch_modal(&mut self, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let raw = self.modal_primary_input.read(cx).text().to_string();
        let branch_name = sanitize_branch_name(&raw);
        if branch_name.is_empty() {
            self.set_error_banner("Enter a valid branch name.", cx);
            return;
        }

        self.close_modal(cx);
        let label = format!("Created and switched to branch {branch_name}");
        self.run_repo_mutation("Creating branch…", Some(label), cx, move || {
            create_branch(&repo_path, &branch_name, None, true)
        });
    }

    pub fn submit_rename_branch_modal(&mut self, old_name: String, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let raw = self.modal_primary_input.read(cx).text().to_string();
        let new_name = sanitize_branch_name(&raw);
        if new_name.is_empty() {
            self.set_error_banner("Enter a valid new branch name.", cx);
            return;
        }
        self.close_modal(cx);
        let label = format!("Renamed branch {old_name} → {new_name}");
        self.run_repo_mutation("Renaming branch…", Some(label), cx, move || {
            rename_branch(&repo_path, &old_name, &new_name)
        });
    }

    pub fn submit_add_remote_modal(&mut self, cx: &mut Context<Self>) {
        let Some(repo_path) = self.repo.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        let name = self.modal_primary_input.read(cx).text().trim().to_string();
        let url = self
            .modal_secondary_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        if name.is_empty() || url.is_empty() {
            self.set_error_banner("Provide both a remote name and URL.", cx);
            return;
        }
        self.close_modal(cx);
        let label = format!("Added remote {name}");
        self.run_repo_mutation("Adding remote…", Some(label), cx, move || {
            add_remote(&repo_path, &name, &url).map(|_| ())
        });
    }

    pub fn track_remote_branch(&mut self, upstream_ref: String, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let Some(local_branch) = repo.status.current_branch.clone() else {
            self.set_error_banner("Cannot configure upstream on a detached HEAD.", cx);
            return;
        };
        let repo_path = repo.path.clone();
        let label = format!("Branch {local_branch} now tracks {upstream_ref}");
        self.run_repo_mutation("Setting upstream…", Some(label), cx, move || {
            set_upstream(&repo_path, &local_branch, &upstream_ref)
        });
    }

    fn run_repo_mutation<F>(
        &mut self,
        busy_label: impl Into<String>,
        success_banner: Option<String>,
        cx: &mut Context<Self>,
        op: F,
    ) where
        F: FnOnce() -> Result<(), GitError> + Send + 'static,
    {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(busy_label.into());
        self.banner = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg.spawn(async move { op() }).await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match res {
                    Ok(()) => {
                        if let Some(msg) = success_banner {
                            this.banner = Some(Banner::Info(msg));
                        }
                        this.refresh_active_repo(cx);
                    }
                    Err(err) => {
                        this.banner = Some(Banner::Error(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn on_refresh_action(&mut self, _: &RefreshRepo, _: &mut Window, cx: &mut Context<Self>) {
        self.refresh_active_repo(cx);
    }

    fn on_switch_changes(&mut self, _: &SwitchChangesTab, _: &mut Window, cx: &mut Context<Self>) {
        self.set_sidebar_tab(SidebarTab::Changes, cx);
    }

    fn on_switch_history(&mut self, _: &SwitchHistoryTab, _: &mut Window, cx: &mut Context<Self>) {
        self.set_sidebar_tab(SidebarTab::History, cx);
    }

    fn on_open_repo_picker(
        &mut self,
        _: &OpenRepoPicker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_modal(ActiveModal::RepositoryPicker, window, cx);
    }

    fn on_open_branch_picker(
        &mut self,
        _: &OpenBranchPicker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.repo.is_some() {
            self.open_modal(ActiveModal::BranchPicker, window, cx);
        }
    }

    fn on_commit_shortcut(&mut self, _: &CommitShortcut, _: &mut Window, cx: &mut Context<Self>) {
        self.submit_commit(cx);
    }

    fn on_dismiss_overlay(&mut self, _: &DismissOverlay, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal != ActiveModal::None {
            self.close_modal(cx);
        } else if self.banner.is_some() {
            self.clear_banner(cx);
        }
    }
}

impl Focusable for GitFastApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GitFastApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("GitFastApp")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_refresh_action))
            .on_action(cx.listener(Self::on_switch_changes))
            .on_action(cx.listener(Self::on_switch_history))
            .on_action(cx.listener(Self::on_open_repo_picker))
            .on_action(cx.listener(Self::on_open_branch_picker))
            .on_action(cx.listener(Self::on_commit_shortcut))
            .on_action(cx.listener(Self::on_dismiss_overlay))
            .size_full()
            .child(render_layout(self, cx))
    }
}

/// Load a complete repository snapshot off the UI thread.
fn load_repo_snapshot(path: PathBuf) -> Result<RepoSnapshot, GitError> {
    let canonical = validate_repository(&path)?;
    let status = get_status(&canonical)?;
    let branches = list_branches(&canonical)?;
    let remotes = list_remotes(&canonical)?;
    let commits = get_commits(&canonical, None, Some(DEFAULT_COMMIT_LIMIT), None)?;

    Ok(RepoSnapshot {
        path: canonical,
        status,
        branches,
        remotes,
        commits,
    })
}
