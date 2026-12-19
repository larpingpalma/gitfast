use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, uniform_list};

use crate::app::GitFastApp;
use crate::git::diff::{DiffLine, DiffLineType, DiffScope, FileDiff, ParsedDiff};
use crate::ui::components::icon::{Icon, octicon_sized};
use crate::ui::theme;

#[derive(Clone)]
struct FlatDiffRow {
    line: DiffLine,
}

fn flatten_diff_rows(parsed: &ParsedDiff) -> Vec<FlatDiffRow> {
    let total: usize = parsed.hunks.iter().map(|h| h.lines.len()).sum();
    let mut rows = Vec::with_capacity(total);
    for hunk in &parsed.hunks {
        for line in &hunk.lines {
            rows.push(FlatDiffRow { line: line.clone() });
        }
    }
    rows
}

/// Metadata header for the diff viewer.
pub struct DiffHeaderMeta {
    pub path: String,
    pub old_path: Option<String>,
    pub badge_label: String,
    pub scope: Option<DiffScope>,
    pub is_commit_diff: bool,
    pub commit_sha: Option<String>,
}

/// Render the unified diff viewer for working changes and commit diffs.
pub fn render_diff_view(
    meta: DiffHeaderMeta,
    diff: Option<&FileDiff>,
    loading: bool,
    list_id: &'static str,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let (additions, deletions) = match diff {
        Some(FileDiff::Text(parsed)) => (Some(parsed.additions), Some(parsed.deletions)),
        _ => (None, None),
    };

    let display_title = match &meta.old_path {
        Some(old) => format!("{old} → {}", meta.path),
        None => meta.path.clone(),
    };

    let stage_toggle_path = meta.path.clone();
    let stage_toggle_scope = meta.scope;

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(35.0))
        .px(px(10.0))
        .bg(theme::bg_surface())
        .border_b_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .min_w_0()
                .child(octicon_sized(Icon::File, 14.0, theme::text_secondary()))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .truncate()
                        .child(display_title),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(3.0))
                        .bg(theme::bg_toolbar())
                        .border_1()
                        .border_color(theme::border())
                        .text_size(px(10.5))
                        .text_color(theme::text_secondary())
                        .flex_shrink_0()
                        .child(meta.badge_label),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_shrink_0()
                .when_some(additions.zip(deletions), |el, (add, del)| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .font_family(theme::mono_font())
                            .text_size(px(11.0))
                            .child(div().text_color(theme::success()).child(format!("+{add}")))
                            .child(div().text_color(theme::danger()).child(format!("-{del}"))),
                    )
                })
                .when_some(stage_toggle_scope, |el, scope| {
                    let (btn_icon, icon_color, label) = match scope {
                        DiffScope::Unstaged => (Icon::Plus, theme::success(), "Stage file"),
                        DiffScope::Staged => (Icon::Dash, theme::text_secondary(), "Unstage file"),
                    };
                    let path_for_click = stage_toggle_path.clone();
                    el.child(
                        div()
                            .id("diff-stage-toggle")
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(theme::bg_elevated())
                            .border_1()
                            .border_color(theme::border_button())
                            .text_size(px(11.5))
                            .text_color(theme::text_primary())
                            .cursor_pointer()
                            .hover(|s| s.border_color(theme::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| match scope {
                                DiffScope::Unstaged => {
                                    this.stage_single_file(path_for_click.clone(), cx)
                                }
                                DiffScope::Staged => {
                                    this.unstage_single_file(path_for_click.clone(), cx)
                                }
                            }))
                            .child(octicon_sized(btn_icon, 13.0, icon_color))
                            .child(label),
                    )
                }),
        );

    let body: AnyElement = if loading {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .text_color(theme::text_secondary())
            .child("Loading diff…")
            .into_any_element()
    } else {
        match diff {
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(theme::text_secondary())
                .child("Select a file to inspect its diff")
                .into_any_element(),
            Some(FileDiff::Binary { file_size }) => {
                let size_text = file_size
                    .map(format_byte_size)
                    .unwrap_or_else(|| "Unknown size".to_string());
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text_primary())
                            .child("Binary file has changed"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme::text_secondary())
                            .child(format!("File size: {size_text}")),
                    )
                    .into_any_element()
            }
            Some(FileDiff::Empty { note }) => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(theme::text_secondary())
                .child(note.clone())
                .into_any_element(),
            Some(FileDiff::Unrenderable { reason }) => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(theme::danger())
                .child(reason.clone())
                .into_any_element(),
            Some(FileDiff::LargeText { byte_size, .. }) => {
                let path = meta.path.clone();
                let old_path = meta.old_path.clone();
                let is_commit = meta.is_commit_diff;
                let commit_sha = meta.commit_sha.clone();
                let scope = meta.scope;
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text_primary())
                            .child(format!(
                                "The diff is too large to be displayed by default ({}).",
                                format_byte_size(*byte_size as u64)
                            )),
                    )
                    .child(
                        div()
                            .id("force-render-large-diff")
                            .px(px(12.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(theme::bg_elevated())
                            .border_1()
                            .border_color(theme::border_button())
                            .text_size(px(12.0))
                            .text_color(theme::text_primary())
                            .cursor_pointer()
                            .hover(|s| s.border_color(theme::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_commit {
                                    if let Some(sha) = commit_sha.clone() {
                                        this.load_commit_diff(
                                            sha,
                                            path.clone(),
                                            old_path.clone(),
                                            true,
                                            cx,
                                        );
                                    }
                                } else if let Some(sc) = scope {
                                    this.load_working_diff(path.clone(), sc, true, cx);
                                }
                            }))
                            .child("Show diff"),
                    )
                    .into_any_element()
            }
            Some(FileDiff::Text(parsed)) => {
                let rows = Arc::new(flatten_diff_rows(parsed));
                let row_count = rows.len();
                let has_bidi = parsed.has_hidden_bidi_chars;

                let list = uniform_list(
                    list_id,
                    row_count,
                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, _cx| {
                        let mut out = Vec::with_capacity(range.len());
                        for ix in range {
                            let row = &rows[ix];
                            out.push(render_diff_row(&row.line));
                        }
                        out
                    }),
                )
                .flex_1()
                .h_full();

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .when(has_bidi, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .py(px(6.0))
                                .bg(theme::banner_error_bg())
                                .border_b_1()
                                .border_color(theme::warning())
                                .text_size(px(11.5))
                                .text_color(theme::warning())
                                .child(octicon_sized(Icon::Alert, 14.0, theme::warning()))
                                .child("Warning: This diff contains hidden bidirectional Unicode characters."),
                        )
                    })
                    .child(list)
                    .into_any_element()
            }
        }
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .bg(theme::bg_base())
        .child(header)
        .child(body)
        .into_any_element()
}

fn render_diff_row(line: &DiffLine) -> AnyElement {
    match line.line_type {
        DiffLineType::Hunk => div()
            .flex()
            .items_center()
            .w_full()
            .h(px(24.0))
            .bg(theme::diff_hunk_bg())
            .border_t_1()
            .border_b_1()
            .border_color(theme::border_subtle())
            .font_family(theme::mono_font())
            .text_size(px(11.0))
            .text_color(theme::diff_hunk_text())
            .child(
                div()
                    .w(px(96.0))
                    .h_full()
                    .bg(theme::diff_hunk_gutter())
                    .border_r_1()
                    .border_color(theme::border_subtle())
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .px(px(8.0))
                    .truncate()
                    .child(SharedString::from(line.text.clone())),
            )
            .into_any_element(),
        DiffLineType::Add | DiffLineType::Delete | DiffLineType::Context => {
            let (row_bg, gutter_bg, prefix_color, text_color) = match line.line_type {
                DiffLineType::Add => (
                    theme::diff_add_bg(),
                    theme::diff_add_gutter(),
                    theme::text_primary(),
                    theme::text_primary(),
                ),
                DiffLineType::Delete => (
                    theme::diff_del_bg(),
                    theme::diff_del_gutter(),
                    theme::diff_del_text(),
                    theme::diff_del_text(),
                ),
                _ => (
                    theme::bg_base(),
                    theme::diff_gutter_bg(),
                    theme::text_secondary(),
                    theme::text_primary(),
                ),
            };

            let old_num = line
                .old_line_number
                .map(|n| n.to_string())
                .unwrap_or_default();
            let new_num = line
                .new_line_number
                .map(|n| n.to_string())
                .unwrap_or_default();

            let (prefix, content) = match line.text.chars().next() {
                Some(ch) => {
                    let len = ch.len_utf8();
                    (&line.text[..len], &line.text[len..])
                }
                None => (" ", ""),
            };

            let content_display = if line.no_trailing_newline {
                format!("{content}  [no newline at EOF]")
            } else {
                content.to_string()
            };

            div()
                .flex()
                .items_center()
                .w_full()
                .h(px(20.0))
                .bg(row_bg)
                .font_family(theme::mono_font())
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(48.0))
                        .h_full()
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .bg(gutter_bg)
                        .text_size(px(11.0))
                        .text_color(theme::text_secondary())
                        .flex_shrink_0()
                        .child(old_num),
                )
                .child(
                    div()
                        .w(px(48.0))
                        .h_full()
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .bg(gutter_bg)
                        .border_r_1()
                        .border_color(theme::border_subtle())
                        .text_size(px(11.0))
                        .text_color(theme::text_secondary())
                        .flex_shrink_0()
                        .child(new_num),
                )
                .child(
                    div()
                        .w(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(prefix_color)
                        .flex_shrink_0()
                        .child(prefix.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pr(px(12.0))
                        .text_color(text_color)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(content_display),
                )
                .into_any_element()
        }
    }
}

fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
