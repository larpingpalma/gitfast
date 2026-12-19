use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

use crate::app::GitFastApp;
use crate::git::remote::default_remote;
use crate::state::ActiveModal;
use crate::ui::components::icon::{Icon, octicon, octicon_sized};
use crate::ui::theme;

/// Render the 50px flush top toolbar: Current repository | Current branch | Fetch/Pull/Push + Refresh.
pub fn render_top_bar(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let repo_name = app
        .repo
        .as_ref()
        .map(|r| r.name.clone())
        .unwrap_or_else(|| "Select repository".to_string());

    let branch_name = app
        .repo
        .as_ref()
        .map(|r| r.current_branch_display())
        .unwrap_or_else(|| "—".to_string());

    let upstream_label = app
        .repo
        .as_ref()
        .and_then(|r| r.status.current_upstream.clone());

    let ahead_behind = app.repo.as_ref().and_then(|r| r.status.ahead_behind);
    let has_remote = app
        .repo
        .as_ref()
        .and_then(|r| default_remote(&r.remotes))
        .is_some();
    let remote_name = app
        .repo
        .as_ref()
        .and_then(|r| default_remote(&r.remotes))
        .map(|rem| rem.name.clone())
        .unwrap_or_else(|| "origin".to_string());

    let has_repo = app.repo.is_some();
    let is_busy = app.busy.is_some();
    let behind = ahead_behind.map(|ab| ab.behind).unwrap_or(0);
    let ahead = ahead_behind.map(|ab| ab.ahead).unwrap_or(0);
    let is_detached = app.repo.as_ref().is_some_and(|r| r.status.is_detached_head);

    let sidebar_w = app.config.sidebar_width;

    // Context-aware primary remote sync segment (Publish / Pull / Push / Fetch)
    let (sync_icon, sync_title, sync_subtitle, sync_action): (Icon, String, String, RemotePrimary) =
        if !has_remote {
            (
                Icon::Plus,
                "Add remote".to_string(),
                "Configure remote URL".to_string(),
                RemotePrimary::AddRemote,
            )
        } else if !is_detached && upstream_label.is_none() {
            (
                Icon::ArrowUp,
                "Publish branch".to_string(),
                format!("Publish this branch to {remote_name}"),
                RemotePrimary::Push,
            )
        } else if !is_detached && behind > 0 {
            (
                Icon::ArrowDown,
                format!("Pull {remote_name}"),
                format!(
                    "Pull {behind} commit{} from {remote_name}",
                    if behind == 1 { "" } else { "s" }
                ),
                RemotePrimary::Pull,
            )
        } else if !is_detached && ahead > 0 {
            (
                Icon::ArrowUp,
                format!("Push {remote_name}"),
                format!(
                    "Push {ahead} commit{} to {remote_name}",
                    if ahead == 1 { "" } else { "s" }
                ),
                RemotePrimary::Push,
            )
        } else {
            (
                Icon::Sync,
                format!("Fetch {remote_name}"),
                "Check for remote changes".to_string(),
                RemotePrimary::Fetch,
            )
        };

    let show_ahead_behind = has_remote && (ahead > 0 || behind > 0);

    div()
        .flex()
        .items_stretch()
        .justify_between()
        .w_full()
        .h(px(50.0))
        .bg(theme::bg_toolbar())
        .border_b_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_stretch()
                .min_w_0()
                .child(
                    // Segment 1: Current repository (flush width matching sidebar)
                    div()
                        .id("top-bar-repo-picker")
                        .flex()
                        .items_center()
                        .w(px(sidebar_w))
                        .h_full()
                        .px(px(10.0))
                        .gap(px(10.0))
                        .border_r_1()
                        .border_color(theme::border())
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::bg_hover()))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_modal(ActiveModal::RepositoryPicker, window, cx);
                        }))
                        .child(octicon(Icon::Repo, theme::text_secondary()))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme::text_secondary())
                                        .child("Current repository"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .truncate()
                                        .child(repo_name),
                                ),
                        )
                        .child(octicon_sized(
                            Icon::ChevronDown,
                            12.0,
                            theme::text_secondary(),
                        )),
                )
                .when(has_repo, |el| {
                    el.child(
                        // Segment 2: Current branch
                        div()
                            .id("top-bar-branch-picker")
                            .flex()
                            .items_center()
                            .w(px(240.0))
                            .h_full()
                            .px(px(10.0))
                            .gap(px(10.0))
                            .border_r_1()
                            .border_color(theme::border())
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::bg_hover()))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_modal(ActiveModal::BranchPicker, window, cx);
                            }))
                            .child(octicon(
                                Icon::GitBranch,
                                if is_detached {
                                    theme::warning()
                                } else {
                                    theme::text_secondary()
                                },
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(if is_detached {
                                                theme::warning()
                                            } else {
                                                theme::text_secondary()
                                            })
                                            .child(if is_detached {
                                                "Detached HEAD"
                                            } else {
                                                "Current branch"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::text_primary())
                                            .truncate()
                                            .child(branch_name),
                                    ),
                            )
                            .child(octicon_sized(
                                Icon::ChevronDown,
                                12.0,
                                theme::text_secondary(),
                            )),
                    )
                })
                .when(has_repo, |el| {
                    el.child(
                        // Segment 3: Primary smart Fetch / Pull / Push / Publish button
                        div()
                            .id("top-bar-remote-primary")
                            .flex()
                            .items_center()
                            .min_w(px(210.0))
                            .max_w(px(260.0))
                            .h_full()
                            .px(px(10.0))
                            .gap(px(10.0))
                            .border_r_1()
                            .border_color(theme::border())
                            .when(!is_busy, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(theme::bg_hover()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        match sync_action {
                                            RemotePrimary::AddRemote => {
                                                this.open_modal(ActiveModal::AddRemote, window, cx)
                                            }
                                            RemotePrimary::Fetch => this.trigger_fetch(cx),
                                            RemotePrimary::Pull => this.trigger_pull(cx),
                                            RemotePrimary::Push => this.trigger_push(cx),
                                        }
                                    }))
                            })
                            .child(octicon(
                                sync_icon,
                                if is_busy {
                                    theme::text_muted()
                                } else {
                                    theme::text_primary()
                                },
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if is_busy {
                                                theme::text_muted()
                                            } else {
                                                theme::text_primary()
                                            })
                                            .truncate()
                                            .child(sync_title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(theme::text_secondary())
                                            .truncate()
                                            .child(app.busy.clone().unwrap_or(sync_subtitle)),
                                    ),
                            )
                            .when(show_ahead_behind, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .h(px(16.0))
                                        .px(px(6.0))
                                        .rounded(px(8.0))
                                        .bg(theme::bg_badge())
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .flex_shrink_0()
                                        .when(behind > 0, |b| {
                                            b.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(2.0))
                                                    .child(behind.to_string())
                                                    .child(octicon_sized(
                                                        Icon::ArrowDown,
                                                        10.0,
                                                        theme::text_primary(),
                                                    )),
                                            )
                                        })
                                        .when(ahead > 0, |a| {
                                            a.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(2.0))
                                                    .child(ahead.to_string())
                                                    .child(octicon_sized(
                                                        Icon::ArrowUp,
                                                        10.0,
                                                        theme::text_primary(),
                                                    )),
                                            )
                                        }),
                                )
                            }),
                    )
                })
                .when(
                    has_repo && has_remote && sync_action != RemotePrimary::Fetch,
                    |el| {
                        // Subtle secondary Fetch button when Push/Pull is the primary action
                        el.child(
                            div()
                                .id("top-bar-fetch-secondary")
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(5.0))
                                .px(px(10.0))
                                .h_full()
                                .border_r_1()
                                .border_color(theme::border())
                                .text_size(px(11.5))
                                .text_color(theme::text_secondary())
                                .when(!is_busy, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::bg_hover())
                                                .text_color(theme::text_primary())
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.trigger_fetch(cx);
                                        }))
                                })
                                .child(octicon_sized(Icon::Sync, 14.0, theme::text_secondary()))
                                .child("Fetch"),
                        )
                    },
                )
                .when(
                    has_repo && has_remote && !is_detached && behind > 0 && ahead > 0,
                    |el| {
                        // Direct Push button when both ahead and behind
                        el.child(
                            div()
                                .id("top-bar-push-secondary")
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(5.0))
                                .px(px(10.0))
                                .h_full()
                                .border_r_1()
                                .border_color(theme::border())
                                .text_size(px(11.5))
                                .text_color(theme::text_secondary())
                                .when(!is_busy, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::bg_hover())
                                                .text_color(theme::text_primary())
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.trigger_push(cx);
                                        }))
                                })
                                .child(octicon_sized(Icon::ArrowUp, 14.0, theme::text_secondary()))
                                .child("Push"),
                        )
                    },
                ),
        )
        .when(has_repo, |el| {
            el.child(
                div()
                    .id("top-bar-refresh")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(40.0))
                    .h_full()
                    .border_l_1()
                    .border_color(theme::border())
                    .when(!is_busy, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(theme::bg_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_active_repo(cx);
                            }))
                    })
                    .child(octicon(
                        Icon::Sync,
                        if is_busy {
                            theme::text_muted()
                        } else {
                            theme::text_secondary()
                        },
                    )),
            )
        })
        .into_any_element()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemotePrimary {
    AddRemote,
    Fetch,
    Pull,
    Push,
}
