use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use crate::app::GitFastApp;
use crate::git::branches::{BranchType, sanitize_branch_name};
use crate::state::ActiveModal;
use crate::ui::components::icon::{Icon, octicon, octicon_sized};
use crate::ui::theme;
use crate::updater::{CURRENT_VERSION, UpdateInfo};

/// Render the active modal dialog or dropdown picker overlay, if any.
pub fn render_modal_overlay(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> Option<AnyElement> {
    if app.modal == ActiveModal::None {
        return None;
    }

    let content: AnyElement = match &app.modal {
        ActiveModal::None => return None,
        ActiveModal::RepositoryPicker => render_repo_picker_modal(app, cx),
        ActiveModal::BranchPicker => render_branch_picker_modal(app, cx),
        ActiveModal::OpenRepository => render_open_repo_modal(app, cx),
        ActiveModal::CloneRepository => render_clone_repo_modal(app, cx),
        ActiveModal::CreateRepository => render_create_repo_modal(app, cx),
        ActiveModal::CreateBranch => render_create_branch_modal(app, cx),
        ActiveModal::RenameBranch { old_name } => {
            render_rename_branch_modal(app, old_name.clone(), cx)
        }
        ActiveModal::DeleteBranch { branch_name } => {
            render_delete_branch_modal(branch_name.clone(), cx)
        }
        ActiveModal::AddRemote => render_add_remote_modal(app, cx),
        ActiveModal::UpdateAvailable(info) => render_update_available_modal(info.clone(), cx),
    };

    Some(
        div()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::bg_overlay())
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_modal(cx);
            }))
            .child(
                div()
                    .id("modal-card-wrapper")
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .child(content),
            )
            .into_any_element(),
    )
}

fn modal_shell(
    title: impl Into<SharedString>,
    width: f32,
    cx: &mut Context<GitFastApp>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .w(px(width))
        .max_h(px(560.0))
        .rounded(px(8.0))
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border())
        .shadow_lg()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(14.0))
                .py(px(10.0))
                .bg(theme::bg_elevated())
                .border_b_1()
                .border_color(theme::border())
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(title.into()),
                )
                .child(
                    div()
                        .id("modal-close-x")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(24.0))
                        .h(px(24.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::bg_hover()))
                        .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx)))
                        .child(octicon(Icon::X, theme::text_secondary())),
                ),
        )
}

fn render_repo_picker_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let active_path = app.repo.as_ref().map(|r| r.path.clone());
    let recent = app.config.recent_repositories.clone();

    modal_shell("Repositories", 480.0, cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .p(px(10.0))
                .border_b_1()
                .border_color(theme::border_subtle())
                .child(modal_btn(
                    "picker-open-local",
                    "Open Local…",
                    true,
                    cx.listener(|this, _, window, cx| {
                        this.open_modal(ActiveModal::OpenRepository, window, cx);
                    }),
                ))
                .child(modal_btn(
                    "picker-clone",
                    "Clone URL…",
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.open_modal(ActiveModal::CloneRepository, window, cx);
                    }),
                ))
                .child(modal_btn(
                    "picker-create",
                    "Create New…",
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.open_modal(ActiveModal::CreateRepository, window, cx);
                    }),
                )),
        )
        .child(
            div()
                .id("recent-repos-scroll")
                .flex()
                .flex_col()
                .max_h(px(360.0))
                .overflow_y_scroll()
                .when(recent.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(20.0))
                            .text_size(px(12.5))
                            .text_color(theme::text_muted())
                            .child("No recent repositories yet. Open, clone, or create one above."),
                    )
                })
                .children(recent.into_iter().enumerate().map(|(idx, r)| {
                    let is_active = active_path.as_ref() == Some(&r.path);
                    let exists = r.path.is_dir();
                    let open_path = r.path.clone();
                    let remove_path = r.path.clone();

                    div()
                        .id(SharedString::from(format!("recent-repo-{idx}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(if is_active {
                            theme::bg_selected()
                        } else {
                            theme::bg_base()
                        })
                        .border_b_1()
                        .border_color(theme::border())
                        .cursor_pointer()
                        .when(!is_active, |el| el.hover(|s| s.bg(theme::bg_hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal(cx);
                            this.open_repository(open_path.clone(), cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(octicon_sized(
                                            Icon::Repo,
                                            14.0,
                                            theme::text_secondary(),
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme::text_primary())
                                                .child(r.name),
                                        )
                                        .when(!exists, |el| {
                                            el.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .text_size(px(10.5))
                                                    .text_color(theme::danger())
                                                    .child(octicon_sized(
                                                        Icon::Alert,
                                                        12.0,
                                                        theme::danger(),
                                                    ))
                                                    .child("missing"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_family(theme::mono_font())
                                        .text_color(theme::text_muted())
                                        .truncate()
                                        .child(r.path.display().to_string()),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("remove-recent-{idx}")))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(3.0))
                                .text_size(px(11.0))
                                .text_color(theme::text_muted())
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::bg_elevated()).text_color(theme::danger()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_recent_repo(remove_path.clone(), cx);
                                }))
                                .child(octicon_sized(Icon::Trash, 13.0, theme::text_muted()))
                                .child("Remove"),
                        )
                })),
        )
        .into_any_element()
}

fn render_branch_picker_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let filter = app
        .branch_filter_input
        .read(cx)
        .text()
        .trim()
        .to_lowercase();

    let branches = app
        .repo
        .as_ref()
        .map(|r| r.branches.clone())
        .unwrap_or_default();

    let local_branches: Vec<_> = branches
        .iter()
        .filter(|b| {
            b.branch_type == BranchType::Local
                && (filter.is_empty() || b.name.to_lowercase().contains(&filter))
        })
        .cloned()
        .collect();

    let remote_branches: Vec<_> = branches
        .iter()
        .filter(|b| {
            b.branch_type == BranchType::Remote
                && (filter.is_empty() || b.name.to_lowercase().contains(&filter))
        })
        .cloned()
        .collect();

    modal_shell("Branches", 460.0, cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .p(px(10.0))
                .border_b_1()
                .border_color(theme::border_subtle())
                .child(octicon_sized(Icon::Search, 15.0, theme::text_muted()))
                .child(div().flex_1().child(app.branch_filter_input.clone()))
                .child(modal_btn(
                    "open-create-branch",
                    "New Branch",
                    true,
                    cx.listener(|this, _, window, cx| {
                        this.open_modal(ActiveModal::CreateBranch, window, cx);
                    }),
                )),
        )
        .child(
            div()
                .id("branch-picker-scroll")
                .flex()
                .flex_col()
                .max_h(px(380.0))
                .overflow_y_scroll()
                .child(branch_group_header("LOCAL BRANCHES", local_branches.len()))
                .children(local_branches.into_iter().enumerate().map(|(idx, b)| {
                    let checkout_b = b.clone();
                    let rename_name = b.name.clone();
                    let delete_name = b.name.clone();
                    let is_head = b.is_head;
                    let upstream = b.upstream.clone();

                    div()
                        .id(SharedString::from(format!("local-branch-{idx}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(7.0))
                        .bg(if is_head {
                            theme::bg_selected()
                        } else {
                            theme::bg_base()
                        })
                        .border_b_1()
                        .border_color(theme::border())
                        .cursor_pointer()
                        .when(!is_head, |el| el.hover(|s| s.bg(theme::bg_hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal(cx);
                            this.switch_to_branch(checkout_b.clone(), cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .w(px(16.0))
                                        .child(if is_head {
                                            octicon_sized(Icon::Check, 14.0, theme::text_white())
                                        } else {
                                            octicon_sized(
                                                Icon::GitBranch,
                                                14.0,
                                                theme::text_secondary(),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(if is_head {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(theme::text_primary())
                                                .truncate()
                                                .child(b.name),
                                        )
                                        .when_some(upstream, |el, up| {
                                            el.child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(theme::text_muted())
                                                    .child(format!("tracks {up}")),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("rename-branch-{idx}")))
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(3.0))
                                        .text_size(px(11.0))
                                        .text_color(theme::text_muted())
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::bg_elevated())
                                                .text_color(theme::text_primary())
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.open_modal(
                                                ActiveModal::RenameBranch {
                                                    old_name: rename_name.clone(),
                                                },
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child("Rename"),
                                )
                                .when(!is_head, |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("del-branch-{idx}")))
                                            .flex()
                                            .items_center()
                                            .gap(px(3.0))
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(3.0))
                                            .text_size(px(11.0))
                                            .text_color(theme::text_muted())
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme::bg_elevated())
                                                    .text_color(theme::danger())
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                this.open_modal(
                                                    ActiveModal::DeleteBranch {
                                                        branch_name: delete_name.clone(),
                                                    },
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(octicon_sized(
                                                Icon::Trash,
                                                12.0,
                                                theme::text_muted(),
                                            ))
                                            .child("Delete"),
                                    )
                                }),
                        )
                }))
                .when(!remote_branches.is_empty(), |el| {
                    el.child(branch_group_header(
                        "REMOTE BRANCHES",
                        remote_branches.len(),
                    ))
                    .children(remote_branches.into_iter().enumerate().map(|(idx, b)| {
                        let checkout_b = b.clone();
                        let track_ref = b.name.clone();
                        div()
                            .id(SharedString::from(format!("remote-branch-{idx}")))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(12.0))
                            .py(px(7.0))
                            .border_b_1()
                            .border_color(theme::border_subtle())
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::bg_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal(cx);
                                this.switch_to_branch(checkout_b.clone(), cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme::text_secondary())
                                    .truncate()
                                    .child(b.name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("track-remote-{idx}")))
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(3.0))
                                            .text_size(px(10.5))
                                            .text_color(theme::accent_hover())
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::bg_elevated()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.close_modal(cx);
                                                this.track_remote_branch(track_ref.clone(), cx);
                                            }))
                                            .child("Set upstream"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(theme::text_muted())
                                            .child("checkout"),
                                    ),
                            )
                    }))
                }),
        )
        .into_any_element()
}

fn render_open_repo_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    modal_shell("Open Local Repository", 480.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("Local repository directory path"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(app.modal_primary_input.clone()))
                        .child(modal_btn(
                            "browse-open-repo",
                            "Browse…",
                            false,
                            cx.listener(|this, _, _, cx| this.browse_folder_into_primary(cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-open-repo",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-open-repo",
                            "Open Repository",
                            true,
                            cx.listener(|this, _, _, cx| this.submit_open_repo_modal(cx)),
                        )),
                ),
        )
        .into_any_element()
}

fn render_clone_repo_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    modal_shell("Clone Repository", 500.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("Repository URL (HTTPS, SSH, or local path)"))
                .child(app.modal_primary_input.clone())
                .child(field_label("Local destination path"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(app.modal_secondary_input.clone()))
                        .child(modal_btn(
                            "browse-clone-dest",
                            "Browse…",
                            false,
                            cx.listener(|this, _, _, cx| this.browse_folder_into_secondary(cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-clone-repo",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-clone-repo",
                            "Clone",
                            true,
                            cx.listener(|this, _, _, cx| this.submit_clone_repo_modal(cx)),
                        )),
                ),
        )
        .into_any_element()
}

fn render_create_repo_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    modal_shell("Create New Repository", 500.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("Repository directory path"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(app.modal_primary_input.clone()))
                        .child(modal_btn(
                            "browse-create-repo",
                            "Browse…",
                            false,
                            cx.listener(|this, _, _, cx| this.browse_folder_into_primary(cx)),
                        )),
                )
                .child(field_label("Initial branch name"))
                .child(app.modal_secondary_input.clone())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-create-repo",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-create-repo",
                            "Create Repository",
                            true,
                            cx.listener(|this, _, _, cx| this.submit_create_repo_modal(cx)),
                        )),
                ),
        )
        .into_any_element()
}

fn render_create_branch_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    let raw = app.modal_primary_input.read(cx).text().to_string();
    let sanitized = sanitize_branch_name(&raw);
    let show_preview = !raw.trim().is_empty() && sanitized != raw.trim();

    modal_shell("Create Branch", 440.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("New branch name (from current HEAD)"))
                .child(app.modal_primary_input.clone())
                .when(show_preview, |el| {
                    el.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::text_secondary())
                            .child(format!("Will be created as: {sanitized}")),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-create-branch",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-create-branch",
                            "Create & Switch",
                            true,
                            cx.listener(|this, _, _, cx| this.submit_create_branch_modal(cx)),
                        )),
                ),
        )
        .into_any_element()
}

fn render_rename_branch_modal(
    app: &GitFastApp,
    old_name: String,
    cx: &mut Context<GitFastApp>,
) -> AnyElement {
    let old_for_submit = old_name.clone();
    modal_shell("Rename Branch", 440.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("New branch name"))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::text_muted())
                        .child(format!("Current name: {old_name}")),
                )
                .child(app.modal_primary_input.clone())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-rename-branch",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-rename-branch",
                            "Rename",
                            true,
                            cx.listener(move |this, _, _, cx| {
                                this.submit_rename_branch_modal(old_for_submit.clone(), cx);
                            }),
                        )),
                ),
        )
        .into_any_element()
}

fn render_add_remote_modal(app: &GitFastApp, cx: &mut Context<GitFastApp>) -> AnyElement {
    modal_shell("Add Remote", 480.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(field_label("Remote name (e.g. origin)"))
                .child(app.modal_primary_input.clone())
                .child(field_label("Remote URL (HTTPS or SSH)"))
                .child(app.modal_secondary_input.clone())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .child(modal_btn(
                            "cancel-add-remote",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "submit-add-remote",
                            "Add Remote",
                            true,
                            cx.listener(|this, _, _, cx| this.submit_add_remote_modal(cx)),
                        )),
                ),
        )
        .into_any_element()
}

fn render_update_available_modal(info: UpdateInfo, cx: &mut Context<GitFastApp>) -> AnyElement {
    let notes_preview: String = info
        .notes
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    let size_mb = if info.asset_size > 0 {
        format!("{:.1} MB", info.asset_size as f64 / (1024.0 * 1024.0))
    } else {
        "installer".to_string()
    };
    let info_for_click = info.clone();

    modal_shell(
        format!("Update Available — gitfast v{}", info.version),
        480.0,
        cx,
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme::text_primary())
                    .child(format!(
                        "A new version of gitfast is available (v{CURRENT_VERSION} → v{}).",
                        info.version
                    )),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .font_family(theme::mono_font())
                    .text_color(theme::text_secondary())
                    .child(format!("Package: {} ({size_mb})", info.asset_name)),
            )
            .when(!notes_preview.is_empty(), |el| {
                el.child(
                    div()
                        .p(px(8.0))
                        .rounded(px(4.0))
                        .bg(theme::bg_toolbar())
                        .border_1()
                        .border_color(theme::border())
                        .text_size(px(11.5))
                        .text_color(theme::text_secondary())
                        .child(notes_preview),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(6.0))
                    .child(modal_btn(
                        "update-later-btn",
                        "Later",
                        false,
                        cx.listener(|this, _, _, cx| this.close_modal(cx)),
                    ))
                    .child(modal_btn(
                        "update-now-btn",
                        "Update Now",
                        true,
                        cx.listener(move |this, _, _, cx| {
                            this.install_available_update(info_for_click.clone(), cx);
                        }),
                    )),
            ),
    )
    .into_any_element()
}

fn render_delete_branch_modal(branch_name: String, cx: &mut Context<GitFastApp>) -> AnyElement {
    let b_safe = branch_name.clone();
    let b_force = branch_name.clone();

    modal_shell("Delete Local Branch", 440.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(14.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::text_primary())
                        .child(format!("Delete local branch \"{branch_name}\"?")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::text_secondary())
                        .child("Safe delete (-d) refuses unmerged branches. Force delete (-D) deletes unconditionally."),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(modal_btn(
                            "cancel-delete-branch",
                            "Cancel",
                            false,
                            cx.listener(|this, _, _, cx| this.close_modal(cx)),
                        ))
                        .child(modal_btn(
                            "confirm-delete-branch-safe",
                            "Delete (-d)",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.close_modal(cx);
                                this.delete_branch(b_safe.clone(), false, cx);
                            }),
                        ))
                        .child(
                            div()
                                .id("confirm-delete-branch-force")
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(5.0))
                                .bg(theme::danger())
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text_primary())
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.close_modal(cx);
                                    this.delete_branch(b_force.clone(), true, cx);
                                }))
                                .child("Force Delete (-D)"),
                        ),
                ),
        )
        .into_any_element()
}

fn branch_group_header(label: &'static str, count: usize) -> gpui::Div {
    div()
        .px(px(12.0))
        .py(px(5.0))
        .bg(theme::bg_base())
        .border_b_1()
        .border_color(theme::border_subtle())
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_muted())
        .child(format!("{label} ({count})"))
}

fn field_label(text: &'static str) -> gpui::Div {
    div()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text_secondary())
        .child(text)
}

fn modal_btn(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(5.0))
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
