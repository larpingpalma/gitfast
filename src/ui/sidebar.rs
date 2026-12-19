use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, uniform_list};

use crate::app::GitFastApp;
use crate::git::diff::DiffScope;
use crate::git::status::FileStatusEntry;
use crate::state::{RepositoryState, SidebarTab};
use crate::ui::commit_panel::render_commit_panel;
use crate::ui::components::icon::{Icon, octicon_sized};
use crate::ui::components::{count_pill, split_dir_and_filename, status_badge};
use crate::ui::theme;

/// Render the left sidebar with Changes | History tabs, file/commit lists, and commit composer.
pub fn render_sidebar(
    app: &GitFastApp,
    repo: &RepositoryState,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let staged_files: Vec<FileStatusEntry> =
        repo.status.staged_files().into_iter().cloned().collect();
    let unstaged_files: Vec<FileStatusEntry> =
        repo.status.unstaged_files().into_iter().cloned().collect();
    let changes_count = repo.status.files.len();

    let tab_bar = div()
        .flex()
        .w_full()
        .h(px(29.0))
        .bg(theme::bg_toolbar())
        .border_b_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(render_tab_button(
            "tab-changes",
            "Changes",
            Some(changes_count),
            app.active_tab == SidebarTab::Changes,
            true,
            cx.listener(|this, _, _, cx| this.set_sidebar_tab(SidebarTab::Changes, cx)),
        ))
        .child(render_tab_button(
            "tab-history",
            "History",
            None,
            app.active_tab == SidebarTab::History,
            false,
            cx.listener(|this, _, _, cx| this.set_sidebar_tab(SidebarTab::History, cx)),
        ));

    let body: AnyElement = match app.active_tab {
        SidebarTab::Changes => {
            let selected = repo.selected_file.clone();
            let staged_len = staged_files.len();
            let unstaged_len = unstaged_files.len();
            let all_staged = changes_count > 0 && unstaged_len == 0;
            let changed_header_label = if changes_count == 1 {
                "1 changed file".to_string()
            } else {
                format!("{changes_count} changed files")
            };

            let changes_header = div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(29.0))
                .px(px(10.0))
                .bg(theme::bg_surface())
                .border_b_1()
                .border_color(theme::border())
                .flex_shrink_0()
                .child(
                    div()
                        .id("changes-check-all")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded(px(3.0))
                        .bg(if all_staged {
                            theme::accent()
                        } else {
                            theme::bg_toolbar()
                        })
                        .border_1()
                        .border_color(if all_staged {
                            theme::accent()
                        } else {
                            theme::border_button()
                        })
                        .when(changes_count > 0, |el| {
                            el.cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if all_staged {
                                        this.unstage_all_files(cx);
                                    } else {
                                        this.stage_all_files(cx);
                                    }
                                }))
                        })
                        .when(all_staged, |el| {
                            el.child(octicon_sized(Icon::Check, 11.0, theme::text_white()))
                        })
                        .when(!all_staged && staged_len > 0, |el| {
                            el.child(octicon_sized(Icon::Dash, 11.0, theme::text_primary()))
                        }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .child(changed_header_label),
                )
                .child(div().w(px(14.0)));

            let file_list = div()
                .id("changes-file-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .bg(theme::bg_base())
                .overflow_y_scroll()
                .when(staged_len == 0 && unstaged_len == 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .py(px(40.0))
                            .px(px(16.0))
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text_primary())
                                    .child("No local changes"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme::text_secondary())
                                    .child("There are no uncommitted changes"),
                            ),
                    )
                })
                .when(staged_len > 0, |el| {
                    el.child(render_section_header(
                        "Staged",
                        staged_len,
                        "Unstage all",
                        "btn-unstage-all",
                        cx.listener(|this, _, _, cx| this.unstage_all_files(cx)),
                    ))
                    .children(staged_files.into_iter().enumerate().map(|(idx, entry)| {
                        let is_selected = selected
                            .as_ref()
                            .is_some_and(|s| s.path == entry.path && s.scope == DiffScope::Staged);
                        render_working_file_row(idx, entry, DiffScope::Staged, is_selected, cx)
                    }))
                })
                .when(unstaged_len > 0, |el| {
                    el.child(render_section_header(
                        "Unstaged",
                        unstaged_len,
                        "Stage all",
                        "btn-stage-all",
                        cx.listener(|this, _, _, cx| this.stage_all_files(cx)),
                    ))
                    .children(unstaged_files.into_iter().enumerate().map(|(idx, entry)| {
                        let is_selected = selected.as_ref().is_some_and(|s| {
                            s.path == entry.path && s.scope == DiffScope::Unstaged
                        });
                        render_working_file_row(idx, entry, DiffScope::Unstaged, is_selected, cx)
                    }))
                });

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(changes_header)
                .child(file_list)
                .child(render_commit_panel(app, repo, cx))
                .into_any_element()
        }
        SidebarTab::History => {
            if repo.commits.is_empty() {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .bg(theme::bg_base())
                    .px(px(16.0))
                    .text_size(px(12.0))
                    .text_color(theme::text_secondary())
                    .child(octicon_sized(Icon::History, 20.0, theme::text_muted()))
                    .child("No commits yet on this branch")
                    .into_any_element()
            } else {
                let commits = Arc::new(repo.commits.clone());
                let selected_sha = repo.selected_commit_sha.clone();
                let count = commits.len();

                uniform_list(
                    "history-commit-list",
                    count,
                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                        let mut items = Vec::with_capacity(range.len());
                        for ix in range {
                            let commit = &commits[ix];
                            let sha = commit.sha.clone();
                            let is_selected = selected_sha.as_deref() == Some(sha.as_str());
                            let author_meta = format!(
                                "{} · {}",
                                commit.author.name,
                                commit.author.format_relative()
                            );
                            let short_sha = commit.short_sha.clone();
                            let summary = commit.summary.clone();
                            let first_tag = commit.tags.first().cloned();

                            items.push(
                                div()
                                    .id(("commit-row", ix))
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .h(px(50.0))
                                    .px(px(10.0))
                                    .border_b_1()
                                    .border_color(theme::border())
                                    .bg(if is_selected {
                                        theme::bg_selected()
                                    } else {
                                        theme::bg_base()
                                    })
                                    .cursor_pointer()
                                    .when(!is_selected, |el| el.hover(|s| s.bg(theme::bg_hover())))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_commit(sha.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if is_selected {
                                                        theme::text_white()
                                                    } else {
                                                        theme::text_primary()
                                                    })
                                                    .truncate()
                                                    .child(summary),
                                            )
                                            .when_some(first_tag, |el, tag| {
                                                el.child(count_pill(
                                                    tag,
                                                    if is_selected {
                                                        theme::bg_base()
                                                    } else {
                                                        theme::text_primary()
                                                    },
                                                    if is_selected {
                                                        theme::text_white()
                                                    } else {
                                                        theme::bg_badge()
                                                    },
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .mt(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(if is_selected {
                                                        theme::text_selected_secondary()
                                                    } else {
                                                        theme::text_secondary()
                                                    })
                                                    .truncate()
                                                    .child(author_meta),
                                            )
                                            .child(
                                                div()
                                                    .font_family(theme::mono_font())
                                                    .text_size(px(10.5))
                                                    .text_color(if is_selected {
                                                        theme::text_selected_secondary()
                                                    } else {
                                                        theme::text_muted()
                                                    })
                                                    .flex_shrink_0()
                                                    .child(short_sha),
                                            ),
                                    ),
                            );
                        }
                        items
                    }),
                )
                .flex_1()
                .h_full()
                .bg(theme::bg_base())
                .into_any_element()
            }
        }
    };

    div()
        .flex()
        .flex_col()
        .w(px(app.config.sidebar_width))
        .h_full()
        .min_h_0()
        .bg(theme::bg_base())
        .border_r_1()
        .border_color(theme::border())
        .flex_shrink_0()
        .child(tab_bar)
        .child(body)
        .into_any_element()
}

fn render_tab_button(
    id: &'static str,
    label: &'static str,
    count: Option<usize>,
    active: bool,
    has_right_border: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .h_full()
        .cursor_pointer()
        .bg(theme::bg_toolbar())
        .when(has_right_border, |el| {
            el.border_r_1().border_color(theme::border())
        })
        .hover(|s| s.bg(theme::bg_hover()))
        .on_click(on_click)
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    theme::text_primary()
                } else {
                    theme::text_secondary()
                })
                .child(label),
        )
        .when_some(count.filter(|&c| c > 0), |el, c| {
            el.child(count_pill(
                c.to_string(),
                theme::text_primary(),
                theme::bg_badge(),
            ))
        })
        .when(active, |el| {
            // Crisp 3px bottom active accent bar
            el.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(3.0))
                    .bg(theme::accent()),
            )
        })
        .into_any_element()
}

fn render_section_header(
    title: &'static str,
    count: usize,
    action_label: &'static str,
    action_id: &'static str,
    on_action: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(24.0))
        .px(px(10.0))
        .bg(theme::bg_toolbar())
        .border_b_1()
        .border_color(theme::border())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_secondary())
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme::text_muted())
                        .child(format!("({count})")),
                ),
        )
        .child(
            div()
                .id(action_id)
                .px(px(5.0))
                .py(px(1.0))
                .rounded(px(3.0))
                .text_size(px(10.5))
                .text_color(theme::renamed())
                .cursor_pointer()
                .hover(|s| s.bg(theme::bg_hover()))
                .on_click(on_action)
                .child(action_label),
        )
        .into_any_element()
}

fn render_working_file_row(
    idx: usize,
    entry: FileStatusEntry,
    scope: DiffScope,
    is_selected: bool,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let kind = match scope {
        DiffScope::Staged => entry.staged_kind(),
        DiffScope::Unstaged => entry.unstaged_kind(),
    };
    let (dir_prefix, file_name) = split_dir_and_filename(&entry.path);
    let dir_owned = dir_prefix.to_string();
    let name_owned = file_name.to_string();

    let select_path = entry.path.clone();
    let action_path = entry.path.clone();
    let discard_entry = entry.clone();
    let is_staged = scope == DiffScope::Staged;

    let scope_tag = match scope {
        DiffScope::Staged => "staged",
        DiffScope::Unstaged => "unstaged",
    };

    div()
        .id(SharedString::from(format!("file-row-{scope_tag}-{idx}")))
        .flex()
        .items_center()
        .justify_between()
        .h(px(29.0))
        .px(px(10.0))
        .gap(px(8.0))
        .bg(if is_selected {
            theme::bg_selected()
        } else {
            theme::bg_base()
        })
        .border_b_1()
        .border_color(if is_selected {
            theme::bg_selected()
        } else {
            theme::border_subtle()
        })
        .cursor_pointer()
        .when(!is_selected, |el| el.hover(|s| s.bg(theme::bg_hover())))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_working_file(select_path.clone(), scope, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .flex_1()
                .child(
                    // Left stage checkbox matching desktop changes list
                    div()
                        .id(SharedString::from(format!("stage-chk-{scope_tag}-{idx}")))
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded(px(3.0))
                        .flex_shrink_0()
                        .bg(if is_staged {
                            if is_selected {
                                theme::text_white()
                            } else {
                                theme::accent()
                            }
                        } else {
                            theme::bg_toolbar()
                        })
                        .border_1()
                        .border_color(if is_staged {
                            if is_selected {
                                theme::text_white()
                            } else {
                                theme::accent()
                            }
                        } else if is_selected {
                            theme::text_selected_secondary()
                        } else {
                            theme::border_button()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            match scope {
                                DiffScope::Unstaged => {
                                    this.stage_single_file(action_path.clone(), cx)
                                }
                                DiffScope::Staged => {
                                    this.unstage_single_file(action_path.clone(), cx)
                                }
                            }
                        }))
                        .when(is_staged, |el| {
                            el.child(octicon_sized(
                                Icon::Check,
                                11.0,
                                if is_selected {
                                    theme::accent()
                                } else {
                                    theme::text_white()
                                },
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(px(12.0))
                        .when(!dir_owned.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_color(if is_selected {
                                        theme::text_selected_secondary()
                                    } else {
                                        theme::text_secondary()
                                    })
                                    .whitespace_nowrap()
                                    .child(dir_owned),
                            )
                        })
                        .child(
                            div()
                                .text_color(if is_selected {
                                    theme::text_white()
                                } else {
                                    theme::text_primary()
                                })
                                .truncate()
                                .child(name_owned),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_shrink_0()
                .when(scope == DiffScope::Unstaged, |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("discard-btn-{idx}")))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::bg_elevated()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.discard_file(discard_entry.clone(), cx);
                            }))
                            .child(octicon_sized(
                                Icon::Undo,
                                12.0,
                                if is_selected {
                                    theme::text_white()
                                } else {
                                    theme::text_muted()
                                },
                            )),
                    )
                })
                // Colored 16px Octicon status icon pinned to the right edge
                .child(status_badge(kind, is_selected)),
        )
        .into_any_element()
}
