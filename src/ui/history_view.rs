use gpui::{AnyElement, ClipboardItem, Context, FontWeight, SharedString, div, prelude::*, px};

use crate::app::GitFastApp;
use crate::state::RepositoryState;
use crate::ui::components::icon::{Icon, octicon_sized};
use crate::ui::components::{count_pill, split_dir_and_filename, status_badge};
use crate::ui::diff_view::{DiffHeaderMeta, render_diff_view};
use crate::ui::theme;

/// Render the History detail pane: commit metadata header, changed files list, and commit diff.
pub fn render_history_view(repo: &RepositoryState, cx: &mut Context<GitFastApp>) -> AnyElement {
    let Some(commit) = repo.selected_commit() else {
        return div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .bg(theme::bg_base())
            .text_size(px(12.5))
            .text_color(theme::text_secondary())
            .child("Select a commit to inspect its details")
            .into_any_element();
    };

    let sha_full = commit.sha.clone();
    let sha_for_copy = commit.sha.clone();
    let short_sha = commit.short_sha.clone();
    let summary = commit.summary.clone();
    let body = commit.body.clone();
    let author_line = format!("{} <{}>", commit.author.name, commit.author.email);
    let date_line = format!(
        "{} ({})",
        commit.author.format_date(),
        commit.author.format_relative()
    );
    let tags = commit.tags.clone();

    let (files_count, lines_added, lines_deleted) = repo
        .selected_commit_changeset
        .as_ref()
        .map(|cs| (cs.files.len(), cs.lines_added, cs.lines_deleted))
        .unwrap_or((0, 0, 0));

    let commit_header = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(14.0))
        .py(px(10.0))
        .bg(theme::bg_surface())
        .border_b_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(octicon_sized(
                            Icon::GitCommit,
                            16.0,
                            theme::text_secondary(),
                        ))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .truncate()
                                .child(summary),
                        ),
                )
                .child(
                    div()
                        .id("copy-commit-sha")
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .h(px(24.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .bg(theme::bg_elevated())
                        .border_1()
                        .border_color(theme::border_button())
                        .font_family(theme::mono_font())
                        .text_size(px(11.0))
                        .text_color(theme::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.border_color(theme::text_primary()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(sha_for_copy.clone()));
                            this.set_info_banner(format!("Copied commit SHA {short_sha}"), cx);
                        }))
                        .child(octicon_sized(Icon::Copy, 13.0, theme::text_secondary()))
                        .child(commit.short_sha.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .text_size(px(11.5))
                .text_color(theme::text_secondary())
                .child(author_line)
                .child("·")
                .child(date_line)
                .when(files_count > 0, |el| {
                    el.child("·")
                        .child(format!(
                            "{files_count} changed file{}",
                            if files_count == 1 { "" } else { "s" }
                        ))
                        .child(
                            div()
                                .font_family(theme::mono_font())
                                .text_color(theme::success())
                                .child(format!("+{lines_added}")),
                        )
                        .child(
                            div()
                                .font_family(theme::mono_font())
                                .text_color(theme::danger())
                                .child(format!("-{lines_deleted}")),
                        )
                })
                .children(
                    tags.into_iter()
                        .map(|tag| count_pill(tag, theme::text_primary(), theme::bg_badge())),
                ),
        )
        .when(!body.is_empty(), |el| {
            el.child(
                div()
                    .mt(px(4.0))
                    .p(px(8.0))
                    .rounded(px(3.0))
                    .bg(theme::bg_toolbar())
                    .border_1()
                    .border_color(theme::border())
                    .text_size(px(12.0))
                    .text_color(theme::text_primary())
                    .child(body),
            )
        });

    let changed_files_panel = {
        let selected_file = repo.selected_commit_file.clone();
        let files = repo
            .selected_commit_changeset
            .as_ref()
            .map(|cs| cs.files.clone())
            .unwrap_or_default();

        div()
            .id("history-changed-files")
            .flex()
            .flex_col()
            .w(px(250.0))
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(theme::bg_base())
            .border_r_1()
            .border_color(theme::border())
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(29.0))
                    .px(px(10.0))
                    .bg(theme::bg_surface())
                    .border_b_1()
                    .border_color(theme::border())
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text_primary())
                    .child(format!(
                        "{files_count} changed file{}",
                        if files_count == 1 { "" } else { "s" }
                    )),
            )
            .when(repo.loading_commit_details && files.is_empty(), |el| {
                el.child(
                    div()
                        .p(px(12.0))
                        .text_size(px(12.0))
                        .text_color(theme::text_secondary())
                        .child("Loading files…"),
                )
            })
            .children(files.into_iter().enumerate().map(|(idx, f)| {
                let is_sel = selected_file.as_deref() == Some(f.path.as_str());
                let (dir, name) = split_dir_and_filename(&f.path);
                let dir_s = dir.to_string();
                let name_s = name.to_string();
                let path = f.path.clone();
                let old_path = f.old_path.clone();
                let sha = sha_full.clone();

                div()
                    .id(SharedString::from(format!("commit-file-{idx}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .h(px(29.0))
                    .px(px(10.0))
                    .bg(if is_sel {
                        theme::bg_selected()
                    } else {
                        theme::bg_base()
                    })
                    .border_b_1()
                    .border_color(if is_sel {
                        theme::bg_selected()
                    } else {
                        theme::border_subtle()
                    })
                    .cursor_pointer()
                    .when(!is_sel, |el| el.hover(|s| s.bg(theme::bg_hover())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit_file(sha.clone(), path.clone(), old_path.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .when(!dir_s.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_color(if is_sel {
                                            theme::text_selected_secondary()
                                        } else {
                                            theme::text_secondary()
                                        })
                                        .whitespace_nowrap()
                                        .child(dir_s),
                                )
                            })
                            .child(
                                div()
                                    .text_color(if is_sel {
                                        theme::text_white()
                                    } else {
                                        theme::text_primary()
                                    })
                                    .truncate()
                                    .child(name_s),
                            ),
                    )
                    .child(status_badge(f.kind, is_sel))
            }))
    };

    let selected_file_entry = repo.selected_commit_changeset.as_ref().and_then(|cs| {
        let sel = repo.selected_commit_file.as_deref()?;
        cs.files.iter().find(|f| f.path == sel)
    });

    let diff_pane = if let Some(file) = selected_file_entry {
        render_diff_view(
            DiffHeaderMeta {
                path: file.path.clone(),
                old_path: file.old_path.clone(),
                badge_label: format!("Commit {}", commit.short_sha),
                scope: None,
                is_commit_diff: true,
                commit_sha: Some(commit.sha.clone()),
            },
            repo.commit_file_diff.as_ref(),
            repo.loading_commit_details && repo.commit_file_diff.is_none(),
            "history-diff-list",
            cx,
        )
    } else {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .bg(theme::bg_base())
            .text_size(px(12.0))
            .text_color(theme::text_secondary())
            .child("Select a changed file to view its diff")
            .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .bg(theme::bg_base())
        .child(commit_header)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(changed_files_panel)
                .child(diff_pane),
        )
        .into_any_element()
}
