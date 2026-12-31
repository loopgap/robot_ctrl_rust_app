//! Native monitoring, connection setup and traffic inspection for the Windows desktop.
mod telemetry;

use crate::{
    app::{
        connection_manager::ConnectionManager, ActiveTab, AppState, LogDirection, NAV_GROUPS,
        UI_SCALE_STEP_PERCENT,
    },
    i18n::{Language, Tr},
    models::{ConnectionStatus, ConnectionType, SerialConfig},
    RobotControlApp,
};
use desktop_ui::{button, Palette};
use gpui::{
    div, img, prelude::*, px, rems, Context, Div, FocusHandle, FontWeight, Image, ImageFormat,
    KeyDownEvent, ScrollHandle, Window,
};
use std::{
    sync::{mpsc::Sender, Arc},
    time::Duration,
};

pub(super) fn run(app: Box<RobotControlApp>) -> Option<Box<RobotControlApp>> {
    desktop_ui::run("Robot Control Suite", app, Workbench::new)
}

struct Workbench {
    app: Option<Box<RobotControlApp>>,
    editor: Sender<Box<RobotControlApp>>,
    focus: FocusHandle,
    navigation: ScrollHandle,
    content: ScrollHandle,
    logo: Arc<Image>,
    menu_open: bool,
}

impl Drop for Workbench {
    fn drop(&mut self) {
        if let Some(app) = &mut self.app {
            app.shutdown();
        }
    }
}

fn row() -> Div {
    div().flex().items_center().flex_wrap().gap_2()
}

fn panel(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_w_0()
        .gap_3()
        .p_4()
        .bg(p.panel)
        .rounded_lg()
        .border_1()
        .border_color(p.line)
}

fn serial_channel(kind: ConnectionType) -> bool {
    matches!(
        kind,
        ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu
    )
}

fn retry_countdown(conn: &ConnectionManager) -> Option<String> {
    if !conn.reconnect_armed() || conn.reconnect_paused() || conn.next_reconnect_at.is_none() {
        return None;
    }
    Some(conn.reconnect_countdown_text())
}

fn status(state: &AppState, p: Palette) -> Div {
    let lang = state.lang();
    let (label, color) = match state.active_status() {
        ConnectionStatus::Connected => (Tr::connected(lang), p.accent),
        ConnectionStatus::Connecting => (Tr::connecting(lang), p.text),
        ConnectionStatus::Error => (Tr::error_label(lang), p.danger),
        ConnectionStatus::HardwareFault => (Tr::hardware_fault(lang), p.danger),
        ConnectionStatus::Disconnected => (Tr::disconnected(lang), p.muted),
    };
    row()
        .text_sm()
        .text_color(color)
        .child(div().size_2().rounded_full().bg(color))
        .child(label)
}

impl Workbench {
    fn new(
        app: Box<RobotControlApp>,
        editor: Sender<Box<RobotControlApp>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let mut delay = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let Ok(next) = this.update_in(cx, |this, window, cx| {
                    let app = this.app.as_mut()?;
                    let state = &app.state;
                    let previous_status = state.active_status();
                    let busy = state.is_any_connected()
                        || state.control.is_running
                        || (state.reconnect_armed() && !state.reconnect_paused())
                        || previous_status == ConnectionStatus::Connecting
                        || state.conn.port_scan_in_progress;
                    let preferences_updated = app.poll_runtime();
                    if busy || preferences_updated || app.state.active_status() != previous_status {
                        cx.notify();
                    }
                    Some(if busy {
                        app.repaint_interval_ms()
                    } else if window.is_window_active() {
                        250
                    } else {
                        500
                    })
                }) else {
                    break;
                };
                let Some(ms) = next else { break };
                delay = ms;
            }
        })
        .detach();
        Self {
            app: Some(app),
            editor,
            focus,
            navigation: ScrollHandle::new(),
            content: ScrollHandle::new(),
            menu_open: false,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../../assets/branding/robot_control_app_64.png").to_vec(),
            )),
        }
    }

    fn open_editor(&mut self, window: &mut Window, tab: ActiveTab) {
        if let Some(mut app) = self.app.take() {
            app.state.active_tab = tab;
            app.previous_tab = tab;
            self.editor
                .send(app)
                .expect("editor waits for the workbench");
            window.remove_window();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = &mut self.app else { return };
        let key = &event.keystroke;
        let mods = key.modifiers;
        match key.key.as_str() {
            "escape" if self.menu_open => {
                self.menu_open = false;
                self.focus.focus(window, cx);
            }
            "f5" => app.state.refresh_ports(),
            "f1" => {
                app.show_shortcuts = true;
                let tab = app.state.active_tab;
                self.open_editor(window, tab);
                return;
            }
            "l" if mods.control && mods.shift => app.state.language = app.state.lang().toggle(),
            "s" if mods.control => app.queue_preferences_save(true),
            "=" | "+" if mods.control => {
                app.set_ui_scale(app.state.ui.ui_scale_percent + UI_SCALE_STEP_PERCENT as u32)
            }
            "-" if mods.control => app.set_ui_scale(
                app.state
                    .ui
                    .ui_scale_percent
                    .saturating_sub(UI_SCALE_STEP_PERCENT as u32),
            ),
            "0" if mods.control => app.reset_ui_scale(),
            _ => return,
        }
        cx.notify();
    }

    fn navigation(
        &self,
        state: &AppState,
        p: Palette,
        narrow: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let lang = state.lang();
        let mut nav = div()
            .id("navigation")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_h_0()
            .bg(p.panel)
            .p_3()
            .gap_1()
            .map(|el| desktop_ui::focus_scroll(el, &self.navigation))
            .when(narrow, |el| el.w_full().max_h(rems(18.)))
            .when(!narrow, |el| {
                el.w(rems(14.)).border_r_1().border_color(p.line).child(
                    row()
                        .flex_shrink_0()
                        .px_2()
                        .py_3()
                        .child(img(self.logo.clone()).size_8())
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(Tr::app_title(lang)),
                        ),
                )
            });
        for &tab in NAV_GROUPS[0].tabs() {
            let title = if tab == ActiveTab::SerialDebug {
                Tr::traffic(lang)
            } else {
                tab.label(lang)
            };
            let active = tab == state.active_tab
                || (tab == ActiveTab::Dashboard
                    && !NAV_GROUPS[0].tabs().contains(&state.active_tab));
            nav = nav.child(
                button(("page", tab as usize), title, p)
                    .justify_start()
                    .bg(p.panel)
                    .aria_selected(active)
                    .when(active, |el| {
                        el.bg(p.selected)
                            .text_color(p.accent)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(app) = &mut this.app {
                            app.state.active_tab = tab;
                        }
                        this.content.set_offset(gpui::Point::default());
                        this.menu_open = false;
                        if narrow {
                            this.focus.focus(window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        nav = nav.child(
            div()
                .mt_4()
                .pt_4()
                .px_3()
                .pb_1()
                .border_t_1()
                .border_color(p.line)
                .text_sm()
                .text_color(p.muted)
                .child(Tr::editor_tools(lang)),
        );
        for &tab in NAV_GROUPS.iter().skip(1).flat_map(|group| group.tabs()) {
            nav = nav.child(
                button(("editor", tab as usize), tab.label(lang), p)
                    .justify_start()
                    .bg(p.panel)
                    .on_click(cx.listener(move |this, _, window, _| this.open_editor(window, tab))),
            );
        }
        nav
    }

    fn channel(state: &AppState) -> String {
        let conn = state.conn.active_conn;
        let config = &state.conn.serial.config;
        match conn {
            ConnectionType::Tcp | ConnectionType::ModbusTcp => {
                format!("{conn}    {}:{}", state.ui.tcp_host, state.ui.tcp_port_text)
            }
            ConnectionType::Udp => format!(
                "{conn}    {}:{}",
                state.ui.udp_remote_host, state.ui.udp_remote_port_text
            ),
            ConnectionType::Can | ConnectionType::CanFd => {
                let mode = match state.lang() {
                    Language::Chinese => "仿真",
                    Language::English => "Simulation",
                };
                format!("{conn}    {mode}")
            }
            _ if config.port_name.is_empty() => conn.to_string(),
            _ => format!(
                "{conn}    {}    {} baud",
                config.port_name, config.baud_rate
            ),
        }
    }

    fn connection(&self, state: &AppState, p: Palette, cx: &Context<Self>) -> Div {
        let lang = state.lang();
        let busy =
            state.is_any_connected() || state.active_status() == ConnectionStatus::Connecting;
        let serial = serial_channel(state.conn.active_conn);
        let mut card = panel(p)
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Tr::channel_settings(lang)),
                    )
                    .child(status(state, p)),
            )
            .child(
                div()
                    .text_lg()
                    .font_family("Consolas")
                    .child(Self::channel(state)),
            );
        if !busy {
            if let Some(countdown) = retry_countdown(&state.conn) {
                card = card.child(
                    row()
                        .child(Tr::reconnect_after_drop(lang))
                        .child(
                            div()
                                .font_family("Consolas")
                                .min_w(rems(4.))
                                .child(countdown),
                        )
                        .child(button("stop-retry", Tr::stop_retry(lang), p).on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(app) = &mut this.app {
                                    app.state.pause_auto_reconnect();
                                }
                                cx.notify();
                            }),
                        )),
                );
            }
            let mut channels = row();
            for &kind in ConnectionType::all() {
                let selected = state.conn.active_conn == kind;
                channels = channels.child(
                    button(("channel", kind as usize), kind.to_string(), p)
                        .aria_selected(selected)
                        .when(selected, |el| {
                            el.bg(p.selected)
                                .text_color(p.accent)
                                .border_color(p.accent)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(app) = &mut this.app {
                                app.state.set_active_connection(kind);
                            }
                            cx.notify();
                        })),
                );
            }
            card = card.child(channels);
            if serial {
                card = card.child(self.serial_settings(state, p, cx));
            }
        }
        let mut actions = row();
        if busy || !serial || !state.conn.serial.config.port_name.is_empty() {
            let label = if busy {
                Tr::disconnect(lang)
            } else {
                Tr::connect(lang)
            };
            actions = actions.child(
                button("connection", label, p)
                    .bg(p.accent)
                    .text_color(p.on_accent)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(app) = &mut this.app else { return };
                        if busy {
                            app.state.disconnect_active();
                        } else {
                            let _ = app.state.connect_active();
                        }
                        cx.notify();
                    })),
            );
        }
        card.child(
            actions.child(button("advanced", Tr::more_settings(lang), p).on_click(
                cx.listener(|this, _, window, _| this.open_editor(window, ActiveTab::Connections)),
            )),
        )
    }

    fn serial_settings(&self, state: &AppState, p: Palette, cx: &Context<Self>) -> Div {
        let lang = state.lang();
        let config = &state.conn.serial.config;
        let mut ports = row().child(Tr::available_ports(lang));
        if state.conn.port_scan_in_progress {
            ports = ports.child(Tr::scanning_ports(lang));
        } else {
            if state.conn.available_ports.is_empty() {
                ports = ports.child(div().text_color(p.muted).child(Tr::no_ports_found(lang)));
            }
            for (index, port) in state.conn.available_ports.iter().enumerate() {
                let selected = port == &config.port_name;
                let name = port.clone();
                ports = ports.child(
                    button(("port", index), name.clone(), p)
                        .aria_selected(selected)
                        .when(selected, |el| {
                            el.bg(p.selected)
                                .text_color(p.accent)
                                .border_color(p.accent)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(app) = &mut this.app {
                                app.state.set_serial_port(&name);
                            }
                            cx.notify();
                        })),
                );
            }
            ports = ports.child(button("refresh", Tr::refresh_ports(lang), p).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(app) = &mut this.app {
                        app.state.refresh_ports();
                    }
                    cx.notify();
                }),
            ));
        }
        let mut speeds = row().child(Tr::baud_rate(lang));
        for &rate in SerialConfig::baud_rates() {
            let selected = rate == config.baud_rate;
            speeds = speeds.child(
                button(("baud", rate as usize), rate.to_string(), p)
                    .aria_selected(selected)
                    .when(selected, |el| {
                        el.bg(p.selected)
                            .text_color(p.accent)
                            .border_color(p.accent)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(app) = &mut this.app {
                            app.state.set_baud_rate(rate);
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .py_3()
            .text_sm()
            .child(ports)
            .child(speeds)
    }

    fn dashboard(&self, state: &AppState, p: Palette, narrow: bool, cx: &Context<Self>) -> Div {
        let lang = state.lang();
        let running = state.control.is_running;
        let counters = [
            (Tr::bytes_received(lang), state.total_bytes_received()),
            (Tr::bytes_sent(lang), state.total_bytes_sent()),
            (Tr::total_errors(lang), state.total_errors()),
        ];
        let overview = panel(p)
            .child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(Self::channel(state)),
                            )
                            .child(status(state, p)),
                    )
                    .child(
                        button("setup", Tr::tab_connections(lang), p)
                            .bg(p.accent)
                            .text_color(p.on_accent)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(app) = &mut this.app {
                                    app.state.active_tab = ActiveTab::Connections;
                                }
                                this.content.set_offset(gpui::Point::default());
                                cx.notify();
                            })),
                    ),
            )
            .child(
                row()
                    .pt_3()
                    .gap_x_6()
                    .border_t_1()
                    .border_color(p.line)
                    .children(counters.into_iter().map(|(label, value)| {
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.)
                            .gap_1()
                            .child(div().text_sm().text_color(p.muted).child(label))
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_2xl()
                                    .child(value.to_string()),
                            )
                    })),
            );
        let control = panel(p).child(
            row()
                .justify_between()
                .child(
                    row()
                        .gap_3()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(Tr::control_loop(lang)),
                        )
                        .child(state.control.algorithm_name())
                        .child(
                            div()
                                .text_sm()
                                .text_color(if running { p.accent } else { p.muted })
                                .child(if running {
                                    Tr::running_label(lang)
                                } else {
                                    Tr::stopped_label(lang)
                                }),
                        ),
                )
                .child(
                    button(
                        "run",
                        if running {
                            Tr::stop_control(lang)
                        } else {
                            Tr::start_control(lang)
                        },
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(app) = &mut this.app {
                            app.state.toggle_running();
                        }
                        cx.notify();
                    })),
                ),
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_shrink_0()
            .child(overview)
            .child(telemetry::telemetry(state, p, narrow))
            .child(control)
            .child(self.traffic(state, p, 4, cx))
    }

    fn traffic(&self, state: &AppState, p: Palette, limit: usize, cx: &Context<Self>) -> Div {
        let lang = state.lang();
        let log = &state.log.log_entries;
        panel(p)
            .child(
                row()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{}   {}",
                        Tr::traffic(lang),
                        log.len()
                    )))
                    .child(
                        button("terminal", Tr::open_terminal(lang), p).on_click(cx.listener(
                            |this, _, window, _| this.open_editor(window, ActiveTab::SerialDebug),
                        )),
                    ),
            )
            .when(log.is_empty(), |el| {
                el.child(
                    div()
                        .py_3()
                        .text_sm()
                        .text_color(p.muted)
                        .child(Tr::empty_traffic(lang)),
                )
            })
            .children(log.iter().rev().take(limit).map(|entry| {
                let (direction, color) = match entry.direction {
                    LogDirection::Tx => ("TX", p.text),
                    LogDirection::Rx => ("RX", p.accent),
                    LogDirection::Info => ("INFO", p.muted),
                };
                row()
                    .gap_x_3()
                    .pt_2()
                    .border_t_1()
                    .border_color(p.line)
                    .font_family("Consolas")
                    .text_sm()
                    .child(div().text_color(p.muted).child(entry.timestamp.clone()))
                    .child(div().text_color(color).child(direction))
                    .child(entry.channel.clone())
                    .child(
                        div()
                            .flex_1()
                            .min_w(rems(7.))
                            .truncate()
                            .child(preview(entry)),
                    )
            }))
    }
}

fn preview(entry: &crate::app::LogEntry) -> String {
    let mut text = String::new();
    let end = entry.data.len().min(96);
    entry.format_bytes_to(&entry.data[..end], &mut text);
    if end < entry.data.len() {
        text.push('…');
    }
    text.replace(['\n', '\r', '\t'], " ")
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(app) = &self.app else {
            return div().into_any_element();
        };
        let state = &app.state;
        let lang = state.lang();
        let p = Palette::new(state.dark_mode, state.high_contrast);
        let rem = desktop_ui::rem_size(state.ui.ui_scale_percent);
        window.set_rem_size(rem);
        let narrow = window.viewport_size().width < rem * 47.;
        let tight = window.viewport_size().width < rem * 27.;
        let (title, page) = match state.active_tab {
            ActiveTab::Connections => (Tr::tab_connections(lang), self.connection(state, p, cx)),
            ActiveTab::SerialDebug => (Tr::traffic(lang), self.traffic(state, p, 80, cx)),
            _ => (
                Tr::tab_dashboard(lang),
                self.dashboard(state, p, narrow, cx),
            ),
        };
        let options = row()
            .child(
                button("language", lang.toggle().label().to_owned(), p).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(app) = &mut this.app {
                            app.state.language = app.state.lang().toggle();
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                button(
                    "theme",
                    if state.dark_mode {
                        Tr::light_mode(lang)
                    } else {
                        Tr::dark_mode(lang)
                    },
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(app) = &mut this.app {
                        app.state.dark_mode = !app.state.dark_mode;
                        app.state.rebuild_theme();
                    }
                    cx.notify();
                })),
            )
            .child(
                button("editor", Tr::full_editor(lang), p).on_click(cx.listener(
                    |this, _, window, _| {
                        if let Some(app) = &this.app {
                            this.open_editor(window, app.state.active_tab);
                        }
                    },
                )),
            );
        let mut bar = row()
            .flex_shrink_0()
            .justify_between()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(p.line)
            .bg(p.panel)
            .when(narrow, |el| {
                el.child(
                    button("menu", Tr::navigation(lang), p).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.menu_open = !this.menu_open;
                            if this.menu_open {
                                this.navigation.set_offset(gpui::Point::default());
                            }
                            this.focus.focus(window, cx);
                            cx.notify();
                        },
                    )),
                )
            });
        if !tight {
            bar = bar.child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            );
        }
        let mut content = div()
            .id(("content", state.active_tab as usize))
            .map(|el| desktop_ui::focus_scroll(el, &self.content))
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .when(tight, |el| {
                el.p_2().child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
            });
        if narrow {
            content = content.child(options);
        } else {
            bar = bar.child(options);
        }
        bar = bar.child(
            button("emergency-stop", Tr::emergency_stop(lang), p)
                .min_h(px(44.))
                .min_w(px(88.))
                .bg(p.danger)
                .text_color(p.on_accent)
                .font_weight(FontWeight::BOLD)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(app) = &mut this.app {
                        app.state.emergency_stop();
                    }
                    cx.notify();
                })),
        );
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(bar)
            .when(narrow && self.menu_open, |el| {
                el.child(self.navigation(state, p, true, cx))
            })
            .child(content.child(page))
            .when(!state.status_message.is_empty(), |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py_2()
                        .border_t_1()
                        .border_color(p.line)
                        .text_sm()
                        .text_color(p.muted)
                        .truncate()
                        .child(state.status_message.clone()),
                )
            });
        div()
            .id("workbench")
            .size_full()
            .flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .bg(p.bg)
            .text_color(p.text)
            .text_base()
            .font_family("Microsoft YaHei UI")
            .when(!narrow, |el| el.child(self.navigation(state, p, false, cx)))
            .child(main)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{DisplayMode, LogEntry};

    #[test]
    fn retry_countdown_only_shows_pending_unpaused_retries() {
        let mut conn = ConnectionManager::new();
        conn.arm_auto_reconnect();
        assert_eq!(retry_countdown(&conn), None);
        conn.next_reconnect_at = Some(std::time::Instant::now() + Duration::from_secs(30));
        assert!(retry_countdown(&conn).unwrap().ends_with('s'));
        conn.pause_auto_reconnect();
        assert_eq!(retry_countdown(&conn), None);
        conn.resume_auto_reconnect();
        assert!(retry_countdown(&conn).is_some());
        conn.clear_reconnect_schedule();
        assert_eq!(retry_countdown(&conn), None);
    }

    #[test]
    fn preview_limits_frame_size_without_changing_terminal_data() {
        let mut entry = LogEntry {
            timestamp: String::new(),
            direction: LogDirection::Rx,
            data: vec![0x41; 1024],
            display_mode: DisplayMode::Hex,
            channel: String::new(),
        };
        assert_eq!(preview(&entry), format!("{}41…", "41 ".repeat(95)));
        assert_eq!(entry.format_data().len(), 3 * 1024 - 1);
        entry.display_mode = DisplayMode::Ascii;
        entry.data = "接收\r\n完成".as_bytes().to_vec();
        assert_eq!(preview(&entry), "接收  完成");
    }
}
