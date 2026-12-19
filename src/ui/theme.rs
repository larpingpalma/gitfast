use gpui::{Hsla, Rgba, rgb, rgba};

// Dark desktop palette modeled on classic dark neutral grays (#24292e / #1d2125 / #2b3137)
// with crisp #141414 dividers and #0366d6 active accent.

/// Main content canvas (diff viewer, file list, commit list).
pub fn bg_base() -> Rgba {
    rgb(0x24292e)
}

/// Top toolbar, tab bar, diff line-number gutter, and text inputs.
pub fn bg_toolbar() -> Rgba {
    rgb(0x1d2125)
}

/// Alternate box surface (section headers, diff header, commit composer, undo bar, modals).
pub fn bg_surface() -> Rgba {
    rgb(0x2b3137)
}

/// Secondary buttons and elevated controls.
pub fn bg_elevated() -> Rgba {
    rgb(0x2f363d)
}

/// Interactive hover state.
pub fn bg_hover() -> Rgba {
    rgb(0x2f363d)
}

/// Active selected list row (bright accent blue).
pub fn bg_selected() -> Rgba {
    rgb(0x0366d6)
}

/// Subtle badge/count pill backing and muted selection.
pub fn bg_badge() -> Rgba {
    rgb(0x444d56)
}

pub fn bg_overlay() -> Rgba {
    rgba(0x00000080)
}

// Borders
/// Primary structural divider between panes, toolbar segments, and boxes.
pub fn border() -> Rgba {
    rgb(0x141414)
}

/// Hairline separator inside lists and diff gutters.
pub fn border_subtle() -> Rgba {
    rgb(0x2f363d)
}

/// Contrast border for inputs and secondary buttons.
pub fn border_contrast() -> Rgba {
    rgb(0x586069)
}

pub fn border_button() -> Rgba {
    rgb(0x737b84)
}

pub fn border_focus() -> Rgba {
    rgb(0x0366d6)
}

// Typography
pub fn text_primary() -> Rgba {
    rgb(0xf6f8fa)
}

pub fn text_white() -> Rgba {
    rgb(0xffffff)
}

pub fn text_selected_secondary() -> Rgba {
    rgb(0xc8e1ff)
}

pub fn text_secondary() -> Rgba {
    rgb(0x959da5)
}

pub fn text_muted() -> Rgba {
    rgb(0x6a737d)
}

// Accents & status semantics
pub fn accent() -> Rgba {
    rgb(0x0366d6)
}

pub fn accent_hover() -> Rgba {
    rgb(0x0a74ee)
}

pub fn accent_disabled() -> Rgba {
    rgb(0x1e4471)
}

pub fn accent_subtle() -> Rgba {
    rgba(0x0366d633)
}

pub fn success() -> Rgba {
    rgb(0x28a745)
}

pub fn danger() -> Rgba {
    rgb(0xd73a49)
}

pub fn warning() -> Rgba {
    rgb(0xdbab09)
}

pub fn renamed() -> Rgba {
    rgb(0x2e8fff)
}

pub fn conflicted() -> Rgba {
    rgb(0xf66a0a)
}

// Diff surface colors
pub fn diff_gutter_bg() -> Rgba {
    rgb(0x1d2125)
}

pub fn diff_add_bg() -> Rgba {
    rgb(0x13341d)
}

pub fn diff_add_gutter() -> Rgba {
    rgb(0x0e2816)
}

pub fn diff_del_bg() -> Rgba {
    rgb(0x45141a)
}

pub fn diff_del_gutter() -> Rgba {
    rgb(0x360f14)
}

pub fn diff_del_text() -> Rgba {
    rgb(0xffeef0)
}

pub fn diff_hunk_bg() -> Rgba {
    rgb(0x1d2125)
}

pub fn diff_hunk_gutter() -> Rgba {
    rgb(0x161a1e)
}

pub fn diff_hunk_text() -> Rgba {
    rgb(0x959da5)
}

pub fn banner_error_bg() -> Rgba {
    rgb(0x4a161b)
}

pub fn banner_info_bg() -> Rgba {
    rgb(0x16324f)
}

pub fn selection_bg() -> Hsla {
    rgba(0x0366d655).into()
}

pub fn mono_font() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        "monospace"
    }
}
