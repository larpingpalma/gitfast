use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Static compile-time table of embedded 16px Primer Octicon SVGs.
const EMBEDDED_ICONS: &[(&str, &[u8])] = &[
    ("icons/repo.svg", include_bytes!("../assets/icons/repo.svg")),
    (
        "icons/git-branch.svg",
        include_bytes!("../assets/icons/git-branch.svg"),
    ),
    ("icons/sync.svg", include_bytes!("../assets/icons/sync.svg")),
    (
        "icons/arrow-down.svg",
        include_bytes!("../assets/icons/arrow-down.svg"),
    ),
    (
        "icons/arrow-up.svg",
        include_bytes!("../assets/icons/arrow-up.svg"),
    ),
    (
        "icons/chevron-down.svg",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/diff-added.svg",
        include_bytes!("../assets/icons/diff-added.svg"),
    ),
    (
        "icons/diff-modified.svg",
        include_bytes!("../assets/icons/diff-modified.svg"),
    ),
    (
        "icons/diff-removed.svg",
        include_bytes!("../assets/icons/diff-removed.svg"),
    ),
    (
        "icons/diff-renamed.svg",
        include_bytes!("../assets/icons/diff-renamed.svg"),
    ),
    ("icons/file.svg", include_bytes!("../assets/icons/file.svg")),
    (
        "icons/check.svg",
        include_bytes!("../assets/icons/check.svg"),
    ),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    ("icons/dash.svg", include_bytes!("../assets/icons/dash.svg")),
    (
        "icons/trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
    (
        "icons/history.svg",
        include_bytes!("../assets/icons/history.svg"),
    ),
    (
        "icons/git-commit.svg",
        include_bytes!("../assets/icons/git-commit.svg"),
    ),
    (
        "icons/alert.svg",
        include_bytes!("../assets/icons/alert.svg"),
    ),
    ("icons/undo.svg", include_bytes!("../assets/icons/undo.svg")),
];

/// Embedded asset source so `gitfast` stays a single portable executable.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let normalized = path.trim_start_matches('/');
        for &(entry_path, bytes) in EMBEDDED_ICONS {
            if entry_path == normalized {
                return Ok(Some(Cow::Borrowed(bytes)));
            }
        }
        Ok(None)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let prefix = path.trim_matches('/');
        let items = EMBEDDED_ICONS
            .iter()
            .filter_map(|&(entry_path, _)| {
                if prefix.is_empty() {
                    Some(SharedString::from(entry_path))
                } else {
                    entry_path
                        .strip_prefix(prefix)
                        .and_then(|rest| rest.strip_prefix('/'))
                        .map(|_| SharedString::from(entry_path))
                }
            })
            .collect();
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::icon::Icon;

    #[test]
    fn all_icons_load_from_embedded_assets() {
        let assets = Assets;
        for icon in Icon::ALL {
            let loaded = assets
                .load(icon.path())
                .expect("asset load should not fail")
                .unwrap_or_else(|| panic!("missing embedded icon asset: {}", icon.path()));
            let text = std::str::from_utf8(&loaded).expect("SVG should be valid UTF-8");
            assert!(
                text.contains("<svg") && text.contains("<path"),
                "invalid SVG content for {}",
                icon.path()
            );
        }

        let listed = assets.list("icons").expect("list icons should succeed");
        assert_eq!(listed.len(), EMBEDDED_ICONS.len());
    }
}
