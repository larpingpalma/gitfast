use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use crate::app::GitFastApp;
use crate::git::diff::DiffScope;
use crate::state::{ActiveModal, Banner, SidebarTab};
use crate::ui::components::icon::{Icon, octicon, octicon_sized};
use crate::ui::diff_view::{DiffHeaderMeta, render_diff_view};
use crate::ui::history_view::render_history_view;
use crate::ui::modals::render_modal_overlay;
use crate::ui::sidebar::render_sidebar;
use crate::ui::theme;
use crate::ui::top_bar::render_top_bar;

/// Render the full application window shell.
pub fn render_layout(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let banner = app.banner.as_ref().map(|b| render_banner(b, cx));

    let repo_state_warning = app.repo.as_ref().and_then(|repo| {
        let mut flags = Vec::new();
        if repo.status.merge_head_found {
            flags.push("Merge in progress");
        }
        if repo.status.rebase_in_progress {
            flags.push("Rebase in progress");
        }
        if repo.status.cherry_pick_in_progress {
            flags.push("Cherry-pick in progress");
        }
        if repo.status.has_conflicts {
            flags.push("Unresolved conflicts");
        }
        if flags.is_empty() {
            None
        } else {
            Some(flags.join(" · "))
        }
    });

    let main_area: AnyElement = match &app.repo {
        None => render_welcome_view(app, cx),
        Some(repo) if repo.unavailable_reason.is_some() => render_unavailable_repo_view(
            repo.name.clone(),
            repo.path.display().to_string(),
            repo.unavailable_reason.clone().unwrap_or_default(),
            repo.path.clone(),
            cx,
        ),
        Some(repo) => {
            let content_pane: AnyElement = match app.active_tab {
                SidebarTab::Changes => {
                    if let Some(sel) = &repo.selected_file {
                        let file_entry = repo.status.files.iter().find(|f| f.path == sel.path);
                        let old_path = file_entry.and_then(|f| f.old_path.clone());
                        let status_label = file_entry
                            .map(|f| match sel.scope {
                                DiffScope::Staged => f.staged_kind().label(),
                                DiffScope::Unstaged => f.unstaged_kind().label(),
                            })
                            .unwrap_or("Changed");
                        let badge = match sel.scope {
                            DiffScope::Staged => format!("{status_label} · Staged"),
                            DiffScope::Unstaged => format!("{status_label} · Unstaged"),
                        };
                        render_diff_view(
                            DiffHeaderMeta {
                                path: sel.path.clone(),
                                old_path,
                                badge_label: badge,
                                scope: Some(sel.scope),
                                is_commit_diff: false,
                                commit_sha: None,
                            },
                            repo.working_diff.as_ref(),
                            repo.loading_diff,
                            "working-diff-list",
                            cx,
                        )
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap(px(8.0))
                            .bg(theme::bg_base())
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(if repo.status.files.is_empty() {
                                        "No local changes"
                                    } else {
                                        "No file selected"
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme::text_secondary())
                                    .child(format!(
                                        "Current repository: {} ({})",
                                        repo.name,
                                        repo.current_branch_display()
                                    )),
                            )
                            .into_any_element()
                    }
                }
                SidebarTab::History => render_history_view(repo, cx),
            };

            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(render_sidebar(app, repo, cx))
                .child(content_pane)
                .into_any_element()
        }
    };

    div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .bg(theme::bg_base())
        .text_color(theme::text_primary())
        .child(render_top_bar(app, cx))
        .when_some(repo_state_warning, |el, msg| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(theme::bg_surface())
                    .border_b_1()
                    .border_color(theme::warning())
                    .text_size(px(12.0))
                    .text_color(theme::warning())
                    .child(octicon_sized(Icon::Alert, 15.0, theme::warning()))
                    .child(msg),
            )
        })
        .when_some(banner, |el, b| el.child(b))
        .child(main_area)
        .when_some(render_modal_overlay(app, cx), |el, modal| el.child(modal))
        .into_any_element()
}

fn render_banner(banner: &Banner, cx: &mut Context<GitFastApp>) -> AnyElement {
    let (bg, border, icon_color, icon_kind, text) = match banner {
        Banner::Error(msg) => (
            theme::banner_error_bg(),
            theme::danger(),
            theme::danger(),
            Icon::Alert,
            msg.clone(),
        ),
        Banner::Info(msg) => (
            theme::banner_info_bg(),
            theme::accent(),
            theme::renamed(),
            Icon::Check,
            msg.clone(),
        ),
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(12.0))
        .py(px(7.0))
        .bg(bg)
        .border_b_1()
        .border_color(border)
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_1()
                .min_w_0()
                .child(octicon(icon_kind, icon_color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(theme::text_primary())
                        .child(text),
                ),
        )
        .child(
            div()
                .id("dismiss-banner")
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .text_size(px(11.5))
                .text_color(theme::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(theme::bg_hover()).text_color(theme::text_primary()))
                .on_click(cx.listener(|this, _, _, cx| this.clear_banner(cx)))
                .child(octicon_sized(Icon::X, 14.0, theme::text_secondary()))
                .child("Dismiss"),
        )
        .into_any_element()
}

fn render_welcome_view(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let recent = app.config.recent_repositories.clone();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .bg(theme::bg_base())
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(460.0))
                .gap(px(16.0))
                .p(px(24.0))
                .rounded(px(6.0))
                .bg(theme::bg_surface())
                .border_1()
                .border_color(theme::border())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(octicon_sized(Icon::Repo, 20.0, theme::accent()))
                                .child(
                                    div()
                                        .text_size(px(20.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .child("gitfast"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme::text_secondary())
                                .child("Fast native Git desktop client built with Rust and GPUI"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(welcome_btn(
                            "welcome-open",
                            "Open Local Repository",
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.open_modal(ActiveModal::OpenRepository, window, cx);
                            }),
                        ))
                        .child(welcome_btn(
                            "welcome-clone",
                            "Clone URL",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.open_modal(ActiveModal::CloneRepository, window, cx);
                            }),
                        ))
                        .child(welcome_btn(
                            "welcome-create",
                            "Create New",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.open_modal(ActiveModal::CreateRepository, window, cx);
                            }),
                        )),
                )
                .when(!recent.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .pt(px(8.0))
                            .border_t_1()
                            .border_color(theme::border())
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_secondary())
                                    .child("Recent repositories"),
                            )
                            .children(recent.into_iter().take(6).enumerate().map(|(idx, r)| {
                                let path = r.path.clone();
                                div()
                                    .id(SharedString::from(format!("welcome-recent-{idx}")))
                                    .flex()
                                    .flex_col()
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::bg_hover()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_repository(path.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::text_primary())
                                            .child(r.name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_family(theme::mono_font())
                                            .text_color(theme::text_secondary())
                                            .truncate()
                                            .child(r.path.display().to_string()),
                                    )
                            })),
                    )
                }),
        )
        .into_any_element()
}

fn render_unavailable_repo_view(
    name: String,
    path_str: String,
    reason: String,
    path: std::path::PathBuf,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let retry_path = path.clone();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .gap(px(10.0))
        .bg(theme::bg_base())
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::danger())
                .child(format!("Can't find \"{name}\"")),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_family(theme::mono_font())
                .text_color(theme::text_secondary())
                .child(path_str),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme::text_secondary())
                .child(reason),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .pt(px(8.0))
                .child(welcome_btn(
                    "retry-unavailable-repo",
                    "Retry",
                    true,
                    cx.listener(move |this, _, _, cx| {
                        this.open_repository(retry_path.clone(), cx);
                    }),
                ))
                .child(welcome_btn(
                    "remove-unavailable-repo",
                    "Remove",
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.remove_recent_repo(path.clone(), cx);
                    }),
                )),
        )
        .into_any_element()
}

fn welcome_btn(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(if primary {
            theme::accent()
        } else {
            theme::bg_elevated()
        })
        .border_1()
        .border_color(if primary {
            theme::accent()
        } else {
            theme::border_button()
        })
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text_white())
        .cursor_pointer()
        .hover(move |s| {
            if primary {
                s.bg(theme::accent_hover())
            } else {
                s.border_color(theme::text_primary())
            }
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
