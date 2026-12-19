use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

use crate::app::GitFastApp;
use crate::state::RepositoryState;
use crate::ui::components::icon::{Icon, octicon_sized};
use crate::ui::theme;

/// Render the bottom-left commit composer and undo-latest-commit bar.
pub fn render_commit_panel(
    app: &GitFastApp,
    repo: &RepositoryState,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let summary_text = app.commit_summary.read(cx).text().trim().to_string();
    let summary_len = summary_text.chars().count();
    let staged_count = repo.status.staged_files().len();
    let has_head_commit = !repo.commits.is_empty();
    let can_commit =
        !summary_text.is_empty() && (staged_count > 0 || repo.commit_amend) && app.busy.is_none();

    let branch_label = repo.current_branch_display();
    let commit_btn_label = if repo.commit_amend {
        "Amend latest commit".to_string()
    } else {
        format!("Commit to {branch_label}")
    };

    let summary_len_color = if summary_len > 72 {
        theme::danger()
    } else if summary_len > 50 {
        theme::warning()
    } else {
        theme::text_muted()
    };

    let latest_commit_for_undo = repo.commits.first().cloned();

    div()
        .flex()
        .flex_col()
        .bg(theme::bg_surface())
        .border_t_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(app.commit_summary.clone()))
                        .when(summary_len > 50, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .font_family(theme::mono_font())
                                    .text_color(summary_len_color)
                                    .flex_shrink_0()
                                    .child(format!("{summary_len}")),
                            )
                        }),
                )
                .child(app.commit_description.clone())
                .child(
                    div()
                        .id("commit-submit-btn")
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .h(px(30.0))
                        .rounded(px(6.0))
                        .bg(if can_commit {
                            theme::accent()
                        } else {
                            theme::accent_disabled()
                        })
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if can_commit {
                            theme::text_white()
                        } else {
                            theme::text_secondary()
                        })
                        .when(can_commit, |el| {
                            el.cursor_pointer()
                                .hover(|s| s.bg(theme::accent_hover()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_commit(cx);
                                }))
                        })
                        .child(commit_btn_label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(render_toggle_chip(
                                    "opt-amend",
                                    "Amend",
                                    repo.commit_amend,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(repo) = &mut this.repo {
                                            repo.commit_amend = !repo.commit_amend;
                                            if repo.commit_amend
                                                && this
                                                    .commit_summary
                                                    .read(cx)
                                                    .text()
                                                    .trim()
                                                    .is_empty()
                                                && let Some(head) = repo.commits.first()
                                            {
                                                let summary = head.summary.clone();
                                                let body = head.body.clone();
                                                this.commit_summary.update(cx, |input, cx| {
                                                    input.set_text(summary, cx)
                                                });
                                                this.commit_description.update(cx, |input, cx| {
                                                    input.set_text(body, cx)
                                                });
                                            }
                                            cx.notify();
                                        }
                                    }),
                                ))
                                .child(render_toggle_chip(
                                    "opt-signoff",
                                    "Sign-off",
                                    repo.commit_sign_off,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(repo) = &mut this.repo {
                                            repo.commit_sign_off = !repo.commit_sign_off;
                                            cx.notify();
                                        }
                                    }),
                                ))
                                .child(render_toggle_chip(
                                    "opt-noverify",
                                    "No-verify",
                                    repo.commit_no_verify,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(repo) = &mut this.repo {
                                            repo.commit_no_verify = !repo.commit_no_verify;
                                            cx.notify();
                                        }
                                    }),
                                )),
                        )
                        .when(staged_count > 0 && !repo.commit_amend, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme::text_secondary())
                                    .child(format!("{staged_count} staged")),
                            )
                        }),
                ),
        )
        .when(has_head_commit, |el| {
            let undo_summary = latest_commit_for_undo
                .as_ref()
                .map(|c| c.summary.clone())
                .unwrap_or_default();
            let undo_ago = latest_commit_for_undo
                .as_ref()
                .map(|c| format!("Committed {}", c.author.format_relative()))
                .unwrap_or_else(|| "Latest commit".to_string());

            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .bg(theme::bg_surface())
                    .border_t_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme::text_secondary())
                                    .truncate()
                                    .child(undo_ago),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text_primary())
                                    .truncate()
                                    .child(undo_summary),
                            ),
                    )
                    .child(
                        div()
                            .id("undo-last-commit-btn")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .h(px(25.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(theme::bg_elevated())
                            .border_1()
                            .border_color(theme::border_button())
                            .text_size(px(12.0))
                            .text_color(theme::text_primary())
                            .flex_shrink_0()
                            .cursor_pointer()
                            .hover(|s| s.border_color(theme::text_primary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.undo_latest_commit(cx);
                            }))
                            .child("Undo"),
                    ),
            )
        })
        .into_any_element()
}

fn render_toggle_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(3.0))
        .px(px(5.0))
        .py(px(1.5))
        .rounded(px(3.0))
        .bg(if active {
            theme::accent_subtle()
        } else {
            theme::bg_toolbar()
        })
        .border_1()
        .border_color(if active {
            theme::accent()
        } else {
            theme::border_contrast()
        })
        .text_size(px(10.5))
        .text_color(if active {
            theme::text_primary()
        } else {
            theme::text_secondary()
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::bg_hover()))
        .on_click(on_click)
        .when(active, |el| {
            el.child(octicon_sized(Icon::Check, 11.0, theme::renamed()))
        })
        .child(label)
        .into_any_element()
}
