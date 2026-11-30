use crate::app::AppState;
use crate::i18n::{Language, Tr};
use crate::models::*;
use crate::services::ConnectionProvider;
use crate::views::ui_kit::{page_header, settings_card};
use egui::{self, Color32, RichText, Ui};

const CONN_LABEL_WIDTH: f32 = 140.0;
const CONN_INPUT_WIDTH: f32 = 240.0;

/// True while a background connect worker owns the active target. The status
/// field also reports `Connecting`, but this guard closes the short window
/// between clicking Connect and the worker updating the status.
fn connect_in_progress(state: &AppState) -> bool {
    match state.conn.active_conn {
        ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu => {
            state.conn.serial_connect_in_progress
        }
        ConnectionType::Tcp | ConnectionType::ModbusTcp => state.conn.tcp_connect_in_progress,
        ConnectionType::Udp | ConnectionType::Can | ConnectionType::CanFd => false,
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    page_header(ui, Tr::tab_connections(lang), "connections");

    settings_card(ui, |ui| {
        ui.label(RichText::new(Tr::protocol(lang)).size(14.0).strong());
        ui.add_space(6.0);

        let conn_types = ConnectionType::all();
        let combo_w = ui.available_width().clamp(180.0, 300.0);
        egui::ComboBox::from_id_salt("conn_type_combo")
            .selected_text(format!("{}", conn_types[state.ui.conn_type_idx]))
            .width(combo_w)
            .show_ui(ui, |ui| {
                for (i, ct) in conn_types.iter().enumerate() {
                    ui.selectable_value(&mut state.ui.conn_type_idx, i, format!("{}", ct));
                }
            });

        state.set_active_connection(conn_types[state.ui.conn_type_idx]);
    });

    ui.add_space(10.0);

    settings_card(ui, |ui| match state.conn.active_conn {
        ConnectionType::Serial => show_serial_config(ui, state),
        ConnectionType::Usb => show_usb_config(ui, state),
        ConnectionType::Tcp | ConnectionType::ModbusTcp => show_tcp_config(ui, state),
        ConnectionType::Udp => show_udp_config(ui, state),
        ConnectionType::Can | ConnectionType::CanFd => show_can_config(ui, state),
        ConnectionType::ModbusRtu => show_modbus_rtu_config(ui, state),
    });

    ui.add_space(10.0);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::mcp_server_label(lang))
                .size(15.0)
                .strong(),
        );
        ui.add_space(8.0);

        ui.label(RichText::new(if lang == Language::Chinese {
            "MCP 是独立的 robot_control_mcp --stdio 可执行文件，不是网络监听服务。旧版端口/Token 输入框已移除。"
        } else {
            "MCP is a separate robot_control_mcp --stdio executable, not a network listener. The legacy port/token fields were removed."
        }));

        ui.label(
            RichText::new("cargo build -p robot_control_rust --bin robot_control_mcp")
                .monospace()
                .color(theme.text_secondary),
        );
    });

    ui.add_space(10.0);

    let status = state.active_status();
    let connected = status.is_connected();
    let connecting = status == ConnectionStatus::Connecting || connect_in_progress(state);
    settings_card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.label(
                RichText::new(if lang == Language::Chinese {
                    "当前目标"
                } else {
                    "Target"
                })
                .size(12.0)
                .color(theme.text_muted),
            );
            ui.label(RichText::new(format!("{}", state.conn.active_conn)).strong());

            let (status_text, status_color) = if connecting {
                (
                    if lang == Language::Chinese {
                        "连接中..."
                    } else {
                        "Connecting..."
                    }
                    .to_string(),
                    theme.status_warn,
                )
            } else if connected {
                (Tr::connected(lang).to_string(), theme.connected_color)
            } else if status.is_error() {
                (format!("{}", status), theme.status_error)
            } else {
                (Tr::disconnected(lang).to_string(), theme.disconnected_color)
            };
            ui.horizontal(|ui| {
                ui.colored_label(status_color, "●");
                ui.label(RichText::new(status_text).color(status_color).strong());
            });
            if connecting {
                ui.spinner();
            }
        });

        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            if connecting {
                let cancel = ui
                    .button(if lang == Language::Chinese {
                        "取消连接"
                    } else {
                        "Cancel"
                    })
                    .on_hover_text(if lang == Language::Chinese {
                        "停止当前连接尝试并回到断开状态"
                    } else {
                        "Stop the pending connect attempt and return to disconnected"
                    });
                if cancel.clicked() {
                    state.disconnect_active();
                    state.status_message = if lang == Language::Chinese {
                        "已取消连接".into()
                    } else {
                        "Connection cancelled".into()
                    };
                }
            } else if connected {
                let disconnect = ui
                    .button(
                        RichText::new(Tr::disconnect(lang))
                            .size(15.0)
                            .color(theme.status_error),
                    )
                    .on_hover_text(if lang == Language::Chinese {
                        "断开当前目标并停止自动重连"
                    } else {
                        "Disconnect the current target and stop auto-reconnect"
                    });
                if disconnect.clicked() {
                    state.disconnect_active();
                    state.status_message =
                        format!("{} {}", state.conn.active_conn, Tr::disconnected(lang));
                }
            } else {
                let connect = ui
                    .button(
                        RichText::new(Tr::connect(lang))
                            .size(15.0)
                            .color(theme.accent_blue),
                    )
                    .on_hover_text(if lang == Language::Chinese {
                        "使用上方配置连接当前目标"
                    } else {
                        "Connect the current target using the settings above"
                    });
                if connect.clicked() {
                    match state.connect_active() {
                        Ok(()) => {
                            state.status_message = if state.active_status().is_connected() {
                                format!("{} {}!", state.conn.active_conn, Tr::connected(lang))
                            } else {
                                format!("Connecting: {}", state.conn.active_conn)
                            }
                        }
                        Err(e) => state.report_error(format!("{}: {}", Tr::error_label(lang), e)),
                    }
                }
            }

            ui.separator();
            if ui
                .checkbox(
                    &mut state.ui.auto_reconnect_enabled,
                    Tr::reconnect_after_drop(lang),
                )
                .changed()
            {
                if state.ui.auto_reconnect_enabled {
                    state.conn.resume_auto_reconnect();
                    state.conn.arm_auto_reconnect();
                } else {
                    state.conn.clear_reconnect_schedule();
                }
            }
            ui.label(Tr::interval_ms_label(lang));
            ui.add(
                egui::DragValue::new(&mut state.ui.auto_reconnect_interval_ms)
                    .range(500..=30000)
                    .speed(50.0),
            );
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if !state.ui.auto_reconnect_enabled {
                ui.label(
                    RichText::new(Tr::background_retry_off(lang))
                        .small()
                        .color(Color32::GRAY),
                );
                return;
            }

            if !state.reconnect_armed() {
                ui.label(
                    RichText::new(Tr::retry_arms_hint(lang))
                        .small()
                        .color(Color32::GRAY),
                );
                return;
            }

            if let Some(countdown) = state.reconnect_countdown_text() {
                ui.label(RichText::new(countdown).small().color(Color32::LIGHT_BLUE));
            } else {
                ui.label(
                    RichText::new(Tr::retry_idle_hint(lang))
                        .small()
                        .color(Color32::GRAY),
                );
            }

            if state.reconnect_paused() {
                if ui.button(Tr::resume_retry(lang)).clicked() {
                    state.resume_auto_reconnect();
                }
            } else if ui.button(Tr::stop_retry(lang)).clicked() {
                state.pause_auto_reconnect();
            }

            if ui.button(Tr::retry_now(lang)).clicked() {
                state.resume_auto_reconnect();
            }
        });

        let message = state.status_message.trim();
        if !message.is_empty() {
            let is_error = state.active_status().is_error();
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(if lang == Language::Chinese {
                        "状态"
                    } else {
                        "Status"
                    })
                    .size(11.0)
                    .color(theme.text_muted),
                );
                ui.label(RichText::new(message).size(11.5).color(if is_error {
                    theme.status_error
                } else {
                    theme.text_secondary
                }));
            });
        }
    });
}

fn show_serial_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new(Tr::serial_config(lang)).size(15.0).strong());
    ui.add_space(10.0);

    // 端口选择
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{}:", Tr::port(lang)));
        egui::ComboBox::from_id_salt("serial_port_combo")
            .selected_text(if state.conn.serial.config.port_name.is_empty() {
                Tr::select_port(lang)
            } else {
                &state.conn.serial.config.port_name
            })
            .width(220.0)
            .show_ui(ui, |ui| {
                for port in &state.conn.available_ports {
                    ui.selectable_value(
                        &mut state.conn.serial.config.port_name,
                        port.clone(),
                        port,
                    );
                }
            });
        let refresh = ui.add_enabled(
            !state.conn.port_scan_in_progress,
            egui::Button::new(Tr::refresh(lang)),
        );
        let refresh = if state.conn.port_scan_in_progress {
            refresh.on_disabled_hover_text(if lang == Language::Chinese {
                "端口扫描正在进行。"
            } else {
                "A port scan is already running."
            })
        } else {
            refresh
        };
        if refresh.clicked() {
            state.refresh_ports();
        }
        if state.conn.port_scan_in_progress {
            ui.spinner();
        }
        if state.conn.serial.config.port_name.trim().is_empty()
            && !state.conn.available_ports.is_empty()
            && ui.button(Tr::use_first_btn(lang)).clicked()
        {
            state.conn.serial.config.port_name = state.conn.available_ports[0].clone();
        }
    });

    if !state.conn.serial.config.port_name.trim().is_empty() {
        let info =
            crate::services::SerialService::get_port_info(&state.conn.serial.config.port_name);
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Port info: {}", info))
                .small()
                .color(Color32::GRAY),
        );
    }

    ui.add_space(8.0);

    if (state.conn.active_conn == ConnectionType::Serial
        || state.conn.active_conn == ConnectionType::Usb
        || state.conn.active_conn == ConnectionType::ModbusRtu)
        && state.conn.available_ports.is_empty()
    {
        let message = if state.conn.port_scan_in_progress {
            match lang {
                crate::i18n::Language::Chinese => "正在扫描串口...",
                crate::i18n::Language::English => "Scanning for ports...",
            }
        } else {
            Tr::no_ports_found(lang)
        };
        ui.label(RichText::new(message).small().color(Color32::GRAY));
    }

    // 波特率
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{}:", Tr::baud_rate(lang)));
        let bauds = SerialConfig::baud_rates();
        egui::ComboBox::from_id_salt("baud_combo")
            .selected_text(format!("{}", state.conn.serial.config.baud_rate))
            .width(130.0)
            .show_ui(ui, |ui| {
                for (i, &baud) in bauds.iter().enumerate() {
                    if ui
                        .selectable_value(&mut state.ui.serial_baud_idx, i, format!("{}", baud))
                        .clicked()
                    {
                        state.conn.serial.config.baud_rate = baud;
                    }
                }
            });
    });

    ui.add_space(10.0);

    egui::Grid::new("serial_params_grid")
        .num_columns(2)
        .spacing([20.0, 12.0])
        .show(ui, |ui| {
            // 数据位
            ui.label(format!("{}:", Tr::data_bits(lang)));
            egui::ComboBox::from_id_salt("databits_combo")
                .selected_text(format!("{}", state.conn.serial.config.data_bits))
                .width(70.0)
                .show_ui(ui, |ui| {
                    for &d in SerialConfig::data_bits_options() {
                        ui.selectable_value(
                            &mut state.conn.serial.config.data_bits,
                            d,
                            format!("{}", d),
                        );
                    }
                });

            ui.end_row();

            // 停止位
            ui.label(format!("{}:", Tr::stop_bits(lang)));
            egui::ComboBox::from_id_salt("stopbits_combo")
                .selected_text(format!("{}", state.conn.serial.config.stop_bits))
                .width(70.0)
                .show_ui(ui, |ui| {
                    for &s in SerialConfig::stop_bits_options() {
                        ui.selectable_value(
                            &mut state.conn.serial.config.stop_bits,
                            s,
                            format!("{}", s),
                        );
                    }
                });
            ui.end_row();

            // 校验
            ui.label(format!("{}:", Tr::parity(lang)));
            egui::ComboBox::from_id_salt("parity_combo")
                .selected_text(&state.conn.serial.config.parity)
                .width(110.0)
                .show_ui(ui, |ui| {
                    for &p in SerialConfig::parity_options() {
                        ui.selectable_value(&mut state.conn.serial.config.parity, p.to_string(), p);
                    }
                });

            ui.end_row();

            // 流控
            ui.label(format!("{}:", Tr::flow_control(lang)));
            egui::ComboBox::from_id_salt("flow_combo")
                .selected_text(&state.conn.serial.config.flow_control)
                .width(170.0)
                .show_ui(ui, |ui| {
                    for &fc in SerialConfig::flow_control_options() {
                        ui.selectable_value(
                            &mut state.conn.serial.config.flow_control,
                            fc.to_string(),
                            fc,
                        );
                    }
                });
            ui.end_row();
        });

    // 可用端口列表
    ui.add_space(12.0);
    ui.collapsing(Tr::available_ports(lang), |ui| {
        if state.conn.available_ports.is_empty() {
            ui.label(Tr::no_ports_found(lang));
        } else {
            for port in &state.conn.available_ports {
                ui.label(format!("- {}", port));
            }
        }
    });
}

fn show_tcp_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new(Tr::tcp_config(lang)).size(15.0).strong());
    ui.add_space(10.0);

    egui::Grid::new("tcp_config_grid")
        .num_columns(2)
        .spacing([20.0, 12.0])
        .show(ui, |ui| {
            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::mode(lang))),
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.ui.tcp_is_server, false, Tr::client(lang));
                ui.selectable_value(&mut state.ui.tcp_is_server, true, Tr::server(lang));
            });
            ui.end_row();

            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::host(lang))),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.tcp_host).desired_width(CONN_INPUT_WIDTH),
            );
            ui.end_row();

            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::port(lang))),
            );
            ui.add(egui::TextEdit::singleline(&mut state.ui.tcp_port_text).desired_width(120.0));
            ui.end_row();
        });

    if state.conn.tcp.is_connected() && !state.conn.tcp.connected_clients.is_empty() {
        ui.add_space(8.0);
        ui.collapsing(Tr::connected_clients(lang), |ui| {
            for client in &state.conn.tcp.connected_clients {
                ui.label(format!("- {}", client));
            }
        });
    }
}

fn show_udp_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new(Tr::udp_config(lang)).size(15.0).strong());
    ui.add_space(10.0);

    egui::Grid::new("udp_config_grid")
        .num_columns(2)
        .spacing([20.0, 12.0])
        .show(ui, |ui| {
            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::local_port(lang))),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.udp_local_port_text).desired_width(120.0),
            );
            ui.end_row();

            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::remote_host(lang))),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.udp_remote_host)
                    .desired_width(CONN_INPUT_WIDTH),
            );
            ui.end_row();

            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::remote_port(lang))),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.udp_remote_port_text).desired_width(120.0),
            );
            ui.end_row();
        });
}

fn show_can_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new(Tr::can_config(lang)).size(15.0).strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(Tr::sw_simulation_hint(lang))
            .size(11.0)
            .color(Color32::GRAY),
    );
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.add_sized(
            [CONN_LABEL_WIDTH, 20.0],
            egui::Label::new(RichText::new(format!("{}:", Tr::bitrate(lang))).strong()),
        );
        let bitrates = CanConfig::standard_bitrates();
        let selected_text = bitrates
            .get(state.ui.can_bitrate_idx)
            .map(|(_, label)| label.to_string())
            .unwrap_or_else(|| format!("{} kbps", state.conn.can.bitrate / 1000));
        egui::ComboBox::from_id_salt("can_arb_bitrate")
            .selected_text(&selected_text)
            .width(160.0)
            .show_ui(ui, |ui| {
                for (i, &(rate, label)) in bitrates.iter().enumerate() {
                    if ui
                        .selectable_value(&mut state.ui.can_bitrate_idx, i, label)
                        .clicked()
                    {
                        state.conn.can.bitrate = rate;
                    }
                }
            });
    });

    ui.add_space(4.0);

    ui.horizontal_wrapped(|ui| {
        ui.add_sized(
            [CONN_LABEL_WIDTH, 20.0],
            egui::Label::new(format!("{}:", Tr::sample_point(lang))),
        );
        let sp_opts = CanConfig::sample_point_options();
        let sp_text = sp_opts
            .get(state.ui.can_sample_point_idx)
            .map(|(_, label)| label.to_string())
            .unwrap_or_else(|| format!("{:.1}%", state.conn.can.config_sample_point * 100.0));
        egui::ComboBox::from_id_salt("can_arb_sp")
            .selected_text(&sp_text)
            .width(100.0)
            .show_ui(ui, |ui| {
                for (i, &(sp, label)) in sp_opts.iter().enumerate() {
                    if ui
                        .selectable_value(&mut state.ui.can_sample_point_idx, i, label)
                        .clicked()
                    {
                        state.conn.can.config_sample_point = sp;
                    }
                }
            });

        ui.add_space(12.0);
        ui.label("SJW:");
        let sjw_opts = CanConfig::sjw_options();
        let sjw_text = format!(
            "{}",
            sjw_opts.get(state.ui.can_sjw_idx).copied().unwrap_or(1)
        );
        egui::ComboBox::from_id_salt("can_arb_sjw")
            .selected_text(&sjw_text)
            .width(60.0)
            .show_ui(ui, |ui| {
                for (i, &sjw) in sjw_opts.iter().enumerate() {
                    ui.selectable_value(&mut state.ui.can_sjw_idx, i, format!("{}", sjw));
                }
            });
    });

    ui.add_space(8.0);

    ui.checkbox(&mut state.conn.can.fd_enabled, Tr::enable_can_fd(lang));

    if state.conn.can.fd_enabled {
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(RichText::new(format!("{}:", Tr::data_bitrate(lang))).strong()),
            );
            let data_rates = CanConfig::fd_data_bitrates();
            let dr_text = data_rates
                .get(state.ui.can_data_bitrate_idx)
                .map(|(_, label)| label.to_string())
                .unwrap_or_else(|| format!("{} Mbps", state.conn.can.data_bitrate / 1_000_000));
            egui::ComboBox::from_id_salt("can_data_bitrate_v2")
                .selected_text(&dr_text)
                .width(160.0)
                .show_ui(ui, |ui| {
                    for (i, &(rate, label)) in data_rates.iter().enumerate() {
                        if ui
                            .selectable_value(&mut state.ui.can_data_bitrate_idx, i, label)
                            .clicked()
                        {
                            state.conn.can.data_bitrate = rate;
                        }
                    }
                });
        });

        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [CONN_LABEL_WIDTH, 20.0],
                egui::Label::new(format!("{}:", Tr::data_sample_point(lang))),
            );
            let sp_opts = CanConfig::sample_point_options();
            let sp_text = sp_opts
                .get(state.ui.can_data_sample_point_idx)
                .map(|(_, label)| label.to_string())
                .unwrap_or("75.0%".into());
            egui::ComboBox::from_id_salt("can_data_sp")
                .selected_text(&sp_text)
                .width(100.0)
                .show_ui(ui, |ui| {
                    for (i, &(_sp, label)) in sp_opts.iter().enumerate() {
                        ui.selectable_value(&mut state.ui.can_data_sample_point_idx, i, label);
                    }
                });

            ui.add_space(12.0);
            ui.label(format!("{} SJW:", Tr::data_bitrate(lang)));
            let sjw_opts = CanConfig::sjw_options();
            let sjw_text = format!(
                "{}",
                sjw_opts
                    .get(state.ui.can_data_sjw_idx)
                    .copied()
                    .unwrap_or(1)
            );
            egui::ComboBox::from_id_salt("can_data_sjw")
                .selected_text(&sjw_text)
                .width(60.0)
                .show_ui(ui, |ui| {
                    for (i, &sjw) in sjw_opts.iter().enumerate() {
                        ui.selectable_value(&mut state.ui.can_data_sjw_idx, i, format!("{}", sjw));
                    }
                });
        });
    }

    ui.add_space(10.0);

    ui.collapsing(Tr::advanced_options(lang), |ui| {
        ui.add_space(4.0);
        ui.checkbox(
            &mut state.conn.can.config_termination,
            Tr::can_termination(lang),
        );
        ui.checkbox(
            &mut state.conn.can.config_listen_only,
            Tr::can_listen_only(lang),
        );
        ui.checkbox(&mut state.conn.can.config_loopback, Tr::can_loopback(lang));
        ui.checkbox(
            &mut state.conn.can.config_auto_retransmit,
            Tr::can_auto_retransmit(lang),
        );
        ui.checkbox(
            &mut state.conn.can.config_error_reporting,
            Tr::can_error_reporting(lang),
        );
    });

    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.label(format!(
            "TX: {}  |  RX: {}  |  Bus Load: {:.1}%",
            state.conn.can.frame_count_tx, state.conn.can.frame_count_rx, state.conn.can.bus_load
        ));
    });

    ui.add_space(6.0);

    let can_running = state.conn.can.is_running;
    let can_btn_text = if can_running {
        Tr::stop(lang).to_string()
    } else {
        Tr::start(lang).to_string()
    };
    let can_btn = ui
        .button(can_btn_text)
        .on_hover_text(if lang == Language::Chinese {
            "与当前目标的连接/断开操作一致：启停 CAN/CAN FD 总线"
        } else {
            "Same as Connect/Disconnect for the active target: start or stop the CAN/CAN FD bus"
        });
    if can_btn.clicked() {
        if can_running {
            state.disconnect_active();
            state.status_message = if lang == Language::Chinese {
                "CAN 总线已停止".into()
            } else {
                "CAN bus stopped".into()
            };
        } else {
            match state.connect_active() {
                Ok(()) => {
                    state.status_message = if lang == Language::Chinese {
                        "CAN 总线已启动".into()
                    } else {
                        "CAN bus started".into()
                    };
                }
                Err(e) => state.report_error(format!("{}: {}", Tr::error_label(lang), e)),
            }
        }
    }
}

fn show_usb_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new(Tr::usb_config(lang)).size(15.0).strong());
    ui.add_space(6.0);
    ui.label(
        RichText::new(match lang {
            crate::i18n::Language::Chinese => {
                "当前仅支持 USB CDC ACM；它复用串口通道。HID/MSC/Audio 等类尚未实现。"
            }
            crate::i18n::Language::English => {
                "Only USB CDC ACM is supported; it uses the serial channel. HID/MSC/Audio are not implemented yet."
            }
        })
        .size(12.0)
        .color(Color32::GRAY),
    );
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{}:", Tr::port(lang)));
        egui::ComboBox::from_id_salt("usb_cdc_port_combo")
            .selected_text(if state.conn.serial.config.port_name.is_empty() {
                Tr::select_port(lang)
            } else {
                &state.conn.serial.config.port_name
            })
            .width(220.0)
            .show_ui(ui, |ui| {
                for port in &state.conn.available_ports {
                    ui.selectable_value(
                        &mut state.conn.serial.config.port_name,
                        port.clone(),
                        port,
                    );
                }
            });
        let refresh = ui.add_enabled(
            !state.conn.port_scan_in_progress,
            egui::Button::new(Tr::refresh(lang)),
        );
        let refresh = if state.conn.port_scan_in_progress {
            refresh.on_disabled_hover_text(if lang == Language::Chinese {
                "端口扫描正在进行。"
            } else {
                "A port scan is already running."
            })
        } else {
            refresh
        };
        if refresh.clicked() {
            state.refresh_ports();
        }
        if state.conn.port_scan_in_progress {
            ui.spinner();
        }
        if state.conn.serial.config.port_name.trim().is_empty()
            && !state.conn.available_ports.is_empty()
            && ui.button(Tr::use_first_btn(lang)).clicked()
        {
            state.conn.serial.config.port_name = state.conn.available_ports[0].clone();
        }
    });

    if state.conn.available_ports.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(if state.conn.port_scan_in_progress {
                if lang == Language::Chinese {
                    "正在扫描 USB CDC ACM 端口..."
                } else {
                    "Scanning for USB CDC ACM ports..."
                }
            } else {
                Tr::no_ports_found(lang)
            })
            .small()
            .color(Color32::GRAY),
        );
    } else if !state.conn.serial.config.port_name.trim().is_empty() {
        let info =
            crate::services::SerialService::get_port_info(&state.conn.serial.config.port_name);
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Port info: {}", info))
                .small()
                .color(Color32::GRAY),
        );
    }
}

fn show_modbus_rtu_config(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    ui.label(RichText::new("Modbus RTU").size(15.0).strong());
    ui.add_space(10.0);

    ui.label(
        RichText::new(if lang == crate::i18n::Language::Chinese {
            "使用串口标签页中的串口参数配置。"
        } else {
            "Uses serial port settings from the Serial tab."
        })
        .size(13.0)
        .color(Color32::GRAY),
    );

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "{}: {}  |  {}: {}",
            Tr::port(lang),
            if state.conn.serial.config.port_name.is_empty() {
                "(none)"
            } else {
                &state.conn.serial.config.port_name
            },
            Tr::baud_rate(lang),
            state.conn.serial.config.baud_rate
        ));
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let refresh = ui.add_enabled(
            !state.conn.port_scan_in_progress,
            egui::Button::new(Tr::refresh_ports(lang)),
        );
        if state.conn.port_scan_in_progress {
            ui.spinner();
            ui.label(
                RichText::new(if lang == Language::Chinese {
                    "正在扫描串口..."
                } else {
                    "Scanning for ports..."
                })
                .small()
                .color(Color32::GRAY),
            );
        }
        if refresh.clicked() {
            state.refresh_ports();
        }
        if state.conn.serial.config.port_name.trim().is_empty()
            && !state.conn.available_ports.is_empty()
            && ui.button(Tr::use_first_btn(lang)).clicked()
        {
            state.conn.serial.config.port_name = state.conn.available_ports[0].clone();
        }
        if state.conn.serial.config.port_name.trim().is_empty()
            && state.conn.available_ports.is_empty()
            && !state.conn.port_scan_in_progress
        {
            ui.label(
                RichText::new(Tr::no_ports_found(lang))
                    .small()
                    .color(Color32::GRAY),
            );
        }
    });
}
