#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod platform;

use std::borrow::Cow;
use std::env;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    App, AssetSource, Bounds, Context, FontWeight, Result, SharedString, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, rgba, size, svg,
};
use gpui_platform::application;

use crate::platform::{
    APP_VERSION, ICON_PNG, InstallConfig, default_install_dir, existing_installed_version,
    launch_installed_app, perform_install, perform_uninstall,
};

static CHECK_SVG: &[u8] = include_bytes!("../../assets/icons/check.svg");
static ALERT_SVG: &[u8] = include_bytes!("../../assets/icons/alert.svg");
static TRASH_SVG: &[u8] = include_bytes!("../../assets/icons/trash.svg");

struct InstallerAssets;

impl AssetSource for InstallerAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "icon.png" => Ok(Some(Cow::Borrowed(ICON_PNG))),
            "check.svg" => Ok(Some(Cow::Borrowed(CHECK_SVG))),
            "alert.svg" => Ok(Some(Cow::Borrowed(ALERT_SVG))),
            "trash.svg" => Ok(Some(Cow::Borrowed(TRASH_SVG))),
            _ => Ok(None),
        }
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![
            "icon.png".into(),
            "check.svg".into(),
            "alert.svg".into(),
            "trash.svg".into(),
        ])
    }
}

#[derive(Debug, Clone, PartialEq)]
enum WizardStage {
    Welcome,
    UninstallConfirm,
    Working {
        title: String,
        status: String,
        progress: f32,
        is_uninstall: bool,
    },
    Finished {
        uninstalled: bool,
    },
    Error {
        message: String,
        was_uninstall: bool,
    },
}

struct SetupWizard {
    stage: WizardStage,
    install_dir_display: String,
    existing_version: Option<String>,
    config: InstallConfig,
    auto_update: bool,
}

impl SetupWizard {
    fn new(uninstall_mode: bool, auto_update: bool, cx: &mut Context<Self>) -> Self {
        let install_dir_display = default_install_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|e| e);
        let existing_version = existing_installed_version();

        let initial_stage = if uninstall_mode {
            WizardStage::UninstallConfirm
        } else {
            WizardStage::Welcome
        };

        let mut wizard = Self {
            stage: initial_stage,
            install_dir_display,
            existing_version,
            config: InstallConfig::default(),
            auto_update,
        };

        if auto_update {
            wizard.start_install(cx);
        }

        wizard
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        let title = if self.auto_update || self.existing_version.is_some() {
            format!("Updating gitfast to v{APP_VERSION}…")
        } else {
            format!("Installing gitfast v{APP_VERSION}…")
        };

        self.stage = WizardStage::Working {
            title: title.clone(),
            status: "Preparing installation…".to_string(),
            progress: 0.05,
            is_uninstall: false,
        };
        cx.notify();

        let cfg = self.config.clone();
        let auto_update = self.auto_update;
        let shared = Arc::new(Mutex::new((
            0.05_f32,
            "Preparing installation…".to_string(),
            false,
        )));
        let shared_worker = Arc::clone(&shared);
        let bg = cx.background_executor().clone();

        let shared_poll = Arc::clone(&shared);
        cx.spawn(async move |this, cx| {
            let install_task = bg.spawn(async move {
                let res = perform_install(&cfg, |pct, msg| {
                    if let Ok(mut guard) = shared_worker.lock() {
                        guard.0 = pct;
                        guard.1 = msg.to_string();
                    }
                });
                if let Ok(mut guard) = shared_worker.lock() {
                    guard.2 = true;
                }
                res
            });

            loop {
                let (pct, status, done) = shared_poll.lock().map(|g| g.clone()).unwrap_or((
                    0.5,
                    "Installing…".to_string(),
                    true,
                ));
                let keep_going = this
                    .update(cx, |this, cx| {
                        if let WizardStage::Working {
                            progress,
                            status: st,
                            ..
                        } = &mut this.stage
                        {
                            *progress = pct;
                            *st = status;
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !keep_going || done {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
            }

            let res = install_task.await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(_) => {
                    if auto_update || this.config.launch_after {
                        let _ = launch_installed_app();
                        if auto_update {
                            cx.quit();
                            return;
                        }
                    }
                    this.stage = WizardStage::Finished { uninstalled: false };
                    cx.notify();
                }
                Err(err) => {
                    this.stage = WizardStage::Error {
                        message: err,
                        was_uninstall: false,
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_uninstall(&mut self, cx: &mut Context<Self>) {
        self.stage = WizardStage::Working {
            title: "Uninstalling gitfast…".to_string(),
            status: "Removing application files…".to_string(),
            progress: 0.15,
            is_uninstall: true,
        };
        cx.notify();

        let shared = Arc::new(Mutex::new((0.15_f32, "Removing shortcuts…".to_string())));
        let shared_worker = Arc::clone(&shared);
        let bg = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    perform_uninstall(|pct, msg| {
                        if let Ok(mut guard) = shared_worker.lock() {
                            *guard = (pct, msg.to_string());
                        }
                    })
                })
                .await;

            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    this.stage = WizardStage::Finished { uninstalled: true };
                    cx.notify();
                }
                Err(err) => {
                    this.stage = WizardStage::Error {
                        message: err,
                        was_uninstall: true,
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for SetupWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stage = self.stage.clone();
        let is_update = self.existing_version.is_some();

        let hero = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .px(px(28.0))
            .py(px(22.0))
            .bg(rgb(0x1d2125))
            .border_b_1()
            .border_color(rgb(0x141414))
            .child(img("icon.png").w(px(58.0)).h(px(58.0)).flex_shrink_0())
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
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0xf6f8fa))
                                    .child("gitfast"),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(12.0))
                                    .bg(rgba(0x0366d633))
                                    .border_1()
                                    .border_color(rgb(0x0366d6))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x79b8ff))
                                    .child(format!("v{APP_VERSION}")),
                            ),
                    )
                    .child(div().text_size(px(12.5)).text_color(rgb(0x959da5)).child(
                        match &self.existing_version {
                            Some(old) => {
                                format!("Installed: v{old} · Fast native Rust & GPUI Git client")
                            }
                            None => "Fast native Rust & GPUI desktop Git client".to_string(),
                        },
                    )),
            );

        let body = match stage {
            WizardStage::Welcome => {
                let install_label = if is_update {
                    format!("Update to v{APP_VERSION}")
                } else {
                    "Install gitfast".to_string()
                };

                div()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .flex_1()
                    .px(px(28.0))
                    .py(px(20.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0x959da5))
                                            .child("INSTALL LOCATION"),
                                    )
                                    .child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(7.0))
                                            .rounded(px(5.0))
                                            .bg(rgb(0x1d2125))
                                            .border_1()
                                            .border_color(rgb(0x3a4149))
                                            .text_size(px(12.0))
                                            .text_color(rgb(0xe6edf3))
                                            .truncate()
                                            .child(self.install_dir_display.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(9.0))
                                    .when(!cfg!(target_os = "macos"), |el| {
                                        el.child(render_option_row(
                                            "opt-desktop",
                                            "Create Desktop shortcut",
                                            self.config.create_desktop_shortcut,
                                            cx.listener(|this, _, _, cx| {
                                                this.config.create_desktop_shortcut =
                                                    !this.config.create_desktop_shortcut;
                                                cx.notify();
                                            }),
                                        ))
                                    })
                                    .child(render_option_row(
                                        "opt-path",
                                        "Add gitfast to user PATH",
                                        self.config.add_to_path,
                                        cx.listener(|this, _, _, cx| {
                                            this.config.add_to_path = !this.config.add_to_path;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(render_option_row(
                                        "opt-launch",
                                        "Launch gitfast when installation finishes",
                                        self.config.launch_after,
                                        cx.listener(|this, _, _, cx| {
                                            this.config.launch_after = !this.config.launch_after;
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt(px(12.0))
                            .border_t_1()
                            .border_color(rgb(0x141414))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .when(is_update, |el| {
                                        el.child(
                                            div()
                                                .id("btn-go-uninstall")
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .h(px(34.0))
                                                .px(px(12.0))
                                                .rounded(px(6.0))
                                                .bg(rgb(0x2f363d))
                                                .border_1()
                                                .border_color(rgb(0x586069))
                                                .text_size(px(12.0))
                                                .text_color(rgb(0xf85149))
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(rgb(0xf85149)))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.stage = WizardStage::UninstallConfirm;
                                                    cx.notify();
                                                }))
                                                .child(
                                                    svg()
                                                        .path("trash.svg")
                                                        .size(px(13.0))
                                                        .text_color(rgb(0xf85149)),
                                                )
                                                .child("Uninstall"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(secondary_btn(
                                        "btn-cancel",
                                        "Cancel",
                                        cx.listener(|_, _, _, cx| cx.quit()),
                                    ))
                                    .child(primary_btn(
                                        "btn-install",
                                        install_label,
                                        cx.listener(|this, _, _, cx| this.start_install(cx)),
                                    )),
                            ),
                    )
            }
            WizardStage::UninstallConfirm => div()
                .flex()
                .flex_col()
                .justify_between()
                .flex_1()
                .px(px(28.0))
                .py(px(22.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf6f8fa))
                                .child("Uninstall gitfast?"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(rgb(0x959da5))
                                .child(format!(
                                    "This will remove gitfast from {}, clean up shortcuts, and remove the PATH entry. Your Git repositories will not be touched.",
                                    self.install_dir_display
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(rgb(0x141414))
                        .child(secondary_btn(
                            "btn-cancel-uninstall",
                            "Cancel",
                            cx.listener(|_, _, _, cx| cx.quit()),
                        ))
                        .child(
                            div()
                                .id("btn-confirm-uninstall")
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(34.0))
                                .px(px(18.0))
                                .rounded(px(6.0))
                                .bg(rgb(0xd73a49))
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(0xe54857)))
                                .on_click(cx.listener(|this, _, _, cx| this.start_uninstall(cx)))
                                .child("Uninstall gitfast"),
                        ),
                ),
            WizardStage::Working {
                title,
                status,
                progress,
                ..
            } => {
                let pct_width = (progress.clamp(0.05, 1.0) * 484.0).round();
                let pct_label = format!("{}%", (progress.clamp(0.0, 1.0) * 100.0).round() as u32);
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .px(px(28.0))
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xf6f8fa))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x79b8ff))
                                    .child(pct_label),
                            ),
                    )
                    .child(
                        div()
                            .w(px(484.0))
                            .h(px(8.0))
                            .rounded(px(4.0))
                            .bg(rgb(0x141414))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(pct_width))
                                    .h_full()
                                    .rounded(px(4.0))
                                    .bg(rgb(0x0366d6)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0x959da5))
                            .child(status),
                    )
            }
            WizardStage::Finished { uninstalled } => div()
                .flex()
                .flex_col()
                .justify_between()
                .flex_1()
                .px(px(28.0))
                .py(px(22.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .mt(px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(42.0))
                                .h(px(42.0))
                                .rounded(px(21.0))
                                .bg(rgba(0x28a7452e))
                                .border_1()
                                .border_color(rgb(0x28a745))
                                .child(
                                    svg()
                                        .path("check.svg")
                                        .size(px(22.0))
                                        .text_color(rgb(0x3fb950)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf6f8fa))
                                        .child(if uninstalled {
                                            "gitfast has been uninstalled".to_string()
                                        } else {
                                            format!("gitfast v{APP_VERSION} is ready")
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(0x959da5))
                                        .child(if uninstalled {
                                            "All shortcuts and installation files were cleaned up."
                                                .to_string()
                                        } else {
                                            format!(
                                                "Installed to {} · Automatic release updates enabled",
                                                self.install_dir_display
                                            )
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(rgb(0x141414))
                        .when(!uninstalled, |el| {
                            el.child(primary_btn(
                                "btn-launch-done",
                                "Launch gitfast".to_string(),
                                cx.listener(|_, _, _, cx| {
                                    let _ = launch_installed_app();
                                    cx.quit();
                                }),
                            ))
                        })
                        .child(secondary_btn(
                            "btn-finish-close",
                            "Close",
                            cx.listener(|_, _, _, cx| cx.quit()),
                        )),
                ),
            WizardStage::Error {
                message,
                was_uninstall,
            } => div()
                .flex()
                .flex_col()
                .justify_between()
                .flex_1()
                .px(px(28.0))
                .py(px(22.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .child(
                            svg()
                                .path("alert.svg")
                                .size(px(22.0))
                                .text_color(rgb(0xf85149))
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf85149))
                                        .child("Setup encountered an error"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(0xe6edf3))
                                        .child(message),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(rgb(0x141414))
                        .child(secondary_btn(
                            "btn-err-close",
                            "Close",
                            cx.listener(|_, _, _, cx| cx.quit()),
                        ))
                        .child(primary_btn(
                            "btn-err-retry",
                            "Retry".to_string(),
                            cx.listener(move |this, _, _, cx| {
                                if was_uninstall {
                                    this.start_uninstall(cx);
                                } else {
                                    this.start_install(cx);
                                }
                            }),
                        )),
                ),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x24292e))
            .text_color(rgb(0xf6f8fa))
            .child(hero)
            .child(body)
    }
}

fn render_option_row(
    id: &'static str,
    label: &'static str,
    checked: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .bg(if checked {
                    rgb(0x0366d6)
                } else {
                    rgb(0x1d2125)
                })
                .border_1()
                .border_color(if checked {
                    rgb(0x0366d6)
                } else {
                    rgb(0x737b84)
                })
                .when(checked, |el| {
                    el.child(
                        svg()
                            .path("check.svg")
                            .size(px(12.0))
                            .text_color(rgb(0xffffff)),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(12.5))
                .text_color(rgb(0xe6edf3))
                .child(label),
        )
}

fn primary_btn(
    id: &'static str,
    label: String,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(18.0))
        .rounded(px(6.0))
        .bg(rgb(0x0366d6))
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xffffff))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x0a74ee)))
        .on_click(on_click)
        .child(label)
}

fn secondary_btn(
    id: &'static str,
    label: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(16.0))
        .rounded(px(6.0))
        .bg(rgb(0x2f363d))
        .border_1()
        .border_color(rgb(0x737b84))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0xf6f8fa))
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(0xf6f8fa)))
        .on_click(on_click)
        .child(label)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/S") || a.eq_ignore_ascii_case("--silent"));
    let uninstall = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall"));
    let auto_update = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--auto-update") || a.eq_ignore_ascii_case("--update"));

    if silent {
        let res = if uninstall {
            perform_uninstall(|_, _| {})
        } else {
            let cfg = InstallConfig {
                launch_after: auto_update,
                ..Default::default()
            };
            perform_install(&cfg, |_, _| {}).map(|_| {
                if auto_update {
                    let _ = launch_installed_app();
                }
            })
        };
        if let Err(err) = res {
            eprintln!("gitfast-setup error: {err}");
            std::process::exit(1);
        }
        return;
    }

    application()
        .with_assets(InstallerAssets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(540.0), px(380.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("gitfast Setup".into()),
                        ..Default::default()
                    }),
                    is_resizable: false,
                    focus: true,
                    show: true,
                    ..Default::default()
                },
                move |_window, cx| cx.new(|cx| SetupWizard::new(uninstall, auto_update, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
