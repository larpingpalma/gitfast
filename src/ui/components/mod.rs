pub mod icon;
pub mod text_input;

use gpui::{Div, Rgba, div, prelude::*, px};

use crate::git::status::FileStatusKind;
use crate::ui::components::icon::{Icon, octicon};
use crate::ui::theme;

pub fn status_badge_color(kind: FileStatusKind) -> Rgba {
    match kind {
        FileStatusKind::New | FileStatusKind::Untracked | FileStatusKind::Copied => {
            theme::success()
        }
        FileStatusKind::Modified => theme::warning(),
        FileStatusKind::Deleted => theme::danger(),
        FileStatusKind::Renamed => theme::renamed(),
        FileStatusKind::Conflicted => theme::conflicted(),
    }
}

/// Map a file status kind to its 16px Octicon glyph.
pub fn status_icon(kind: FileStatusKind) -> Icon {
    match kind {
        FileStatusKind::New | FileStatusKind::Untracked | FileStatusKind::Copied => Icon::DiffAdded,
        FileStatusKind::Modified => Icon::DiffModified,
        FileStatusKind::Deleted => Icon::DiffRemoved,
        FileStatusKind::Renamed => Icon::DiffRenamed,
        FileStatusKind::Conflicted => Icon::Alert,
    }
}

/// Colored 16px Octicon file-status indicator (switches to white on selected blue rows).
pub fn status_badge(kind: FileStatusKind, selected: bool) -> Div {
    let color = if selected {
        theme::text_white()
    } else {
        status_badge_color(kind)
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(16.0))
        .h(px(16.0))
        .flex_shrink_0()
        .child(octicon(status_icon(kind), color))
}

/// Split a repo-relative path into `(optional_dir_prefix, file_name)`.
pub fn split_dir_and_filename(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(idx) => (&path[..=idx], &path[idx + 1..]),
        None => ("", path),
    }
}

/// Compact badge pill (counts, tags, metadata).
pub fn count_pill(label: impl Into<gpui::SharedString>, fg: Rgba, bg: Rgba) -> Div {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(20.0))
        .bg(bg)
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(label.into())
}
