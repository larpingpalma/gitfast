use gpui::{Hsla, Svg, prelude::*, px, svg};

/// Bundled 16px Primer Octicons SVGs (MIT-licensed; see `THIRD_PARTY_NOTICES.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Repo,
    GitBranch,
    Sync,
    ArrowDown,
    ArrowUp,
    ChevronDown,
    DiffAdded,
    DiffModified,
    DiffRemoved,
    DiffRenamed,
    File,
    Check,
    Copy,
    X,
    Search,
    Plus,
    Dash,
    Trash,
    History,
    GitCommit,
    Alert,
    Undo,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: &'static [Icon] = &[
        Icon::Repo,
        Icon::GitBranch,
        Icon::Sync,
        Icon::ArrowDown,
        Icon::ArrowUp,
        Icon::ChevronDown,
        Icon::DiffAdded,
        Icon::DiffModified,
        Icon::DiffRemoved,
        Icon::DiffRenamed,
        Icon::File,
        Icon::Check,
        Icon::Copy,
        Icon::X,
        Icon::Search,
        Icon::Plus,
        Icon::Dash,
        Icon::Trash,
        Icon::History,
        Icon::GitCommit,
        Icon::Alert,
        Icon::Undo,
    ];

    pub const fn path(self) -> &'static str {
        match self {
            Icon::Repo => "icons/repo.svg",
            Icon::GitBranch => "icons/git-branch.svg",
            Icon::Sync => "icons/sync.svg",
            Icon::ArrowDown => "icons/arrow-down.svg",
            Icon::ArrowUp => "icons/arrow-up.svg",
            Icon::ChevronDown => "icons/chevron-down.svg",
            Icon::DiffAdded => "icons/diff-added.svg",
            Icon::DiffModified => "icons/diff-modified.svg",
            Icon::DiffRemoved => "icons/diff-removed.svg",
            Icon::DiffRenamed => "icons/diff-renamed.svg",
            Icon::File => "icons/file.svg",
            Icon::Check => "icons/check.svg",
            Icon::Copy => "icons/copy.svg",
            Icon::X => "icons/x.svg",
            Icon::Search => "icons/search.svg",
            Icon::Plus => "icons/plus.svg",
            Icon::Dash => "icons/dash.svg",
            Icon::Trash => "icons/trash.svg",
            Icon::History => "icons/history.svg",
            Icon::GitCommit => "icons/git-commit.svg",
            Icon::Alert => "icons/alert.svg",
            Icon::Undo => "icons/undo.svg",
        }
    }
}

/// Render a crisp 16px Octicon SVG with an explicit fill color.
pub fn octicon(icon: Icon, color: impl Into<Hsla>) -> Svg {
    octicon_sized(icon, 16.0, color)
}

/// Render an Octicon SVG at a custom square pixel size with an explicit fill color.
pub fn octicon_sized(icon: Icon, size_px: f32, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size_px))
        .text_color(color.into())
        .flex_shrink_0()
}
