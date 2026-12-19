use std::path::PathBuf;

use crate::config::repo_display_name;
use crate::git::branches::Branch;
use crate::git::diff::{DiffScope, FileDiff};
use crate::git::log::{ChangesetData, Commit};
use crate::git::remote::Remote;
use crate::git::status::StatusResult;
use crate::updater::UpdateInfo;

/// Active left-sidebar view tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Changes,
    History,
}

/// Active modal or popover dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    RepositoryPicker,
    BranchPicker,
    OpenRepository,
    CloneRepository,
    CreateRepository,
    CreateBranch,
    RenameBranch { old_name: String },
    DeleteBranch { branch_name: String },
    AddRemote,
    UpdateAvailable(UpdateInfo),
}

/// Currently selected file in the Changes sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedWorkingFile {
    pub path: String,
    pub scope: DiffScope,
}

/// Feedback banner shown at the top of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    Error(String),
    Info(String),
}

/// Loaded snapshot of an active Git repository, refreshed off the UI thread.
#[derive(Debug, Clone)]
pub struct RepoSnapshot {
    pub path: PathBuf,
    pub status: StatusResult,
    pub branches: Vec<Branch>,
    pub remotes: Vec<Remote>,
    pub commits: Vec<Commit>,
}

/// In-memory state for the active repository.
#[derive(Debug, Clone)]
pub struct RepositoryState {
    pub path: PathBuf,
    pub name: String,
    pub status: StatusResult,
    pub branches: Vec<Branch>,
    pub remotes: Vec<Remote>,
    pub commits: Vec<Commit>,
    pub selected_file: Option<SelectedWorkingFile>,
    pub working_diff: Option<FileDiff>,
    pub loading_diff: bool,
    pub selected_commit_sha: Option<String>,
    pub selected_commit_changeset: Option<ChangesetData>,
    pub selected_commit_file: Option<String>,
    pub commit_file_diff: Option<FileDiff>,
    pub loading_commit_details: bool,
    pub last_committed: Option<(String, String)>,
    pub commit_amend: bool,
    pub commit_no_verify: bool,
    pub commit_sign_off: bool,
    pub unavailable_reason: Option<String>,
}

impl RepositoryState {
    pub fn from_path(path: PathBuf) -> Self {
        let name = repo_display_name(&path);
        Self {
            path,
            name,
            status: StatusResult::default(),
            branches: Vec::new(),
            remotes: Vec::new(),
            commits: Vec::new(),
            selected_file: None,
            working_diff: None,
            loading_diff: false,
            selected_commit_sha: None,
            selected_commit_changeset: None,
            selected_commit_file: None,
            commit_file_diff: None,
            loading_commit_details: false,
            last_committed: None,
            commit_amend: false,
            commit_no_verify: false,
            commit_sign_off: false,
            unavailable_reason: None,
        }
    }

    pub fn apply_snapshot(&mut self, snapshot: RepoSnapshot) {
        self.status = snapshot.status;
        self.branches = snapshot.branches;
        self.remotes = snapshot.remotes;
        self.commits = snapshot.commits;
        self.unavailable_reason = None;

        // Reconcile selected working-tree file after refresh
        if let Some(sel) = &self.selected_file {
            let still_exists = match sel.scope {
                DiffScope::Staged => self
                    .status
                    .files
                    .iter()
                    .any(|f| f.path == sel.path && f.is_staged()),
                DiffScope::Unstaged => self
                    .status
                    .files
                    .iter()
                    .any(|f| f.path == sel.path && f.is_unstaged()),
            };
            if !still_exists {
                self.selected_file = None;
                self.working_diff = None;
            }
        }

        if self.selected_file.is_none() {
            if let Some(first_unstaged) = self.status.unstaged_files().first() {
                self.selected_file = Some(SelectedWorkingFile {
                    path: first_unstaged.path.clone(),
                    scope: DiffScope::Unstaged,
                });
            } else if let Some(first_staged) = self.status.staged_files().first() {
                self.selected_file = Some(SelectedWorkingFile {
                    path: first_staged.path.clone(),
                    scope: DiffScope::Staged,
                });
            }
        }

        // Reconcile selected commit in History
        if let Some(sha) = &self.selected_commit_sha
            && !self.commits.iter().any(|c| &c.sha == sha)
        {
            self.selected_commit_sha = None;
            self.selected_commit_changeset = None;
            self.selected_commit_file = None;
            self.commit_file_diff = None;
        }

        if self.selected_commit_sha.is_none()
            && let Some(first) = self.commits.first()
        {
            self.selected_commit_sha = Some(first.sha.clone());
        }
    }

    pub fn selected_commit(&self) -> Option<&Commit> {
        let sha = self.selected_commit_sha.as_deref()?;
        self.commits.iter().find(|c| c.sha == sha)
    }

    pub fn current_branch_display(&self) -> String {
        if self.status.is_detached_head {
            let short = self
                .status
                .current_tip
                .as_deref()
                .map(|s| &s[..s.len().min(7)])
                .unwrap_or("HEAD");
            format!("Detached ({short})")
        } else if let Some(name) = &self.status.current_branch {
            name.clone()
        } else {
            "No branch".to_string()
        }
    }
}
