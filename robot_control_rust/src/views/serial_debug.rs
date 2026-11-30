use crate::app::{ActiveTab, AppState, DisplayMode, LogDirection};
use crate::i18n::{Language, Tr};
use crate::models::packet::parse_hex_string;
use crate::models::ConnectionStatus;
use crate::views::ui_kit::{page_header, settings_card};
use egui::{self, Color32, RichText, ScrollArea, TextEdit, Ui};

/// Reason a HEX send buffer cannot be converted to bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HexInputError {
    Empty,
    OddDigitCount,
    InvalidCharacter,
}

impl HexInputError {
    pub(crate) fn message(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Empty, Language::Chinese) => "HEX 输入为空。",
            (Self::Empty, Language::English) => "HEX input is empty.",
            (Self::OddDigitCount, Language::Chinese) => "HEX 需要偶数个十六进制位（如 AA 01 FF）。",
            (Self::OddDigitCount, Language::English) => {
                "HEX needs an even number of digits (e.g. AA 01 FF)."
            }
            (Self::InvalidCharacter, Language::Chinese) => {
                "HEX 含有非十六进制字符，请使用 0-9 与 A-F。"
            }
            (Self::InvalidCharacter, Language::English) => {
                "HEX contains non-hex characters; use 0-9 and A-F."
            }
        }
    }
}

/// Validate a HEX send buffer before conversion. Length/whitespace handling
/// mirrors `parse_hex_string` so accepted input always yields the bytes shown.
pub(crate) fn validate_hex_input(text: &str) -> Result<usize, HexInputError> {
    let cleaned = text.trim().replace([' ', ','], "");
    let digits = if cleaned.starts_with("0x") || cleaned.starts_with("0X") {
        &cleaned[2..]
    } else {
        cleaned.as_str()
    };
    if digits.is_empty() {
        return Err(HexInputError::Empty);
    }
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(HexInputError::InvalidCharacter);
    }
    if !digits.len().is_multiple_of(2) {
        return Err(HexInputError::OddDigitCount);
    }
    Ok(digits.len() / 2)
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let active_status = state.active_status();
    let link_ready = active_status.is_connected();
    let connecting = active_status == ConnectionStatus::Connecting;
    page_header(ui, Tr::tab_terminal(lang), "terminal");

    settings_card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(format!("{}:", Tr::display(lang)));
            ui.selectable_value(
                &mut state.ui.display_mode,
                DisplayMode::Hex,
                Tr::display_mode_hex(lang),
            );
            ui.selectable_value(
                &mut state.ui.display_mode,
                DisplayMode::Ascii,
                Tr::display_mode_ascii(lang),
            );
            ui.selectable_value(
                &mut state.ui.display_mode,
                DisplayMode::Mixed,
                Tr::display_mode_mixed(lang),
            );

            ui.separator();
            ui.checkbox(&mut state.ui.auto_scroll, Tr::auto_scroll(lang));

            ui.separator();
            if ui.button(Tr::clear(lang)).clicked() {
                state.log.log_entries.clear();
            }

            ui.separator();
            ui.label(format!(
                "{}: {}",
                Tr::entries(lang),
                state.log.log_entries.len()
            ));
        });
    });

    ui.add_space(10.0);

    let available = ui.available_height() - 140.0;
    let log_height = available.max(120.0);

    settings_card(ui, |ui| {
        if state.log.log_entries.is_empty() {
            crate::views::ui_kit::empty_state(
                ui,
                "term",
                Tr::no_data_yet(lang),
                if link_ready {
                    if lang == Language::Chinese {
                        "链路已就绪：发送数据或等待接收，原始收发帧会显示在这里。"
                    } else {
                        "Link ready: send data or wait for RX; raw frames appear here."
                    }
                } else if lang == Language::Chinese {
                    "连接通道并发送数据后，这里会显示原始收发日志。"
                } else {
                    "Connect a link and send data to see raw TX/RX logs here."
                },
                &theme,
            );
            ui.add_space(4.0);
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    if ui
                        .button(if lang == Language::Chinese {
                            "打开连接管理"
                        } else {
                            "Open Connections"
                        })
                        .on_hover_text(if lang == Language::Chinese {
                            "配置并连接当前通信通道"
                        } else {
                            "Configure and connect the active link"
                        })
                        .clicked()
                    {
                        state.active_tab = ActiveTab::Connections;
                    }
                    if !link_ready
                        && ui
                            .add_enabled(
                                !state.conn.port_scan_in_progress,
                                egui::Button::new(Tr::refresh_ports(lang)),
                            )
                            .on_hover_text(if lang == Language::Chinese {
                                "重新扫描可用串口"
                            } else {
                                "Re-scan available serial ports"
                            })
                            .clicked()
                    {
                        state.refresh_ports();
                    }
                });
            });
            ui.add_space(6.0);
        } else {
            let display_mode = state.ui.display_mode;
            let entries = &state.log.log_entries;
            let row_height = 20.0;
            ScrollArea::vertical()
                .max_height(log_height)
                .auto_shrink([false; 2])
                .stick_to_bottom(state.ui.auto_scroll)
                .show_rows(ui, row_height, entries.len(), |ui, row_range| {
                    ui.set_min_width(ui.available_width());
                    for index in row_range {
                        let entry = &entries[index];
                        let (prefix, color, bg_chip) = match entry.direction {
                            LogDirection::Tx => {
                                ("TX", theme.tx_color, theme.tx_color.gamma_multiply(0.18))
                            }
                            LogDirection::Rx => {
                                ("RX", theme.rx_color, theme.rx_color.gamma_multiply(0.18))
                            }
                            LogDirection::Info => (
                                "INFO",
                                theme.info_color,
                                theme.info_color.gamma_multiply(0.18),
                            ),
                        };

                        let formatted = format_data_with_mode(&entry.data, display_mode);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(&entry.timestamp)
                                    .size(11.0)
                                    .color(theme.text_muted)
                                    .monospace(),
                            );
                            ui.label(
                                RichText::new(format!("[{}]", entry.channel))
                                    .size(11.0)
                                    .color(theme.text_label),
                            );
                            egui::Frame::NONE
                                .fill(bg_chip)
                                .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
                                .corner_radius(3.0)
                                .inner_margin(egui::Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(prefix)
                                            .size(10.5)
                                            .color(color)
                                            .strong()
                                            .monospace(),
                                    );
                                });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&formatted)
                                        .size(12.5)
                                        .color(theme.text_primary)
                                        .monospace(),
                                )
                                .truncate(),
                            );
                        });
                    }
                });
        }
    });

    ui.add_space(10.0);

    settings_card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.checkbox(&mut state.ui.send_hex, Tr::display_mode_hex(lang));
            ui.checkbox(&mut state.ui.send_with_newline, Tr::newline(lang));

            if state.ui.send_with_newline {
                egui::ComboBox::from_id_salt("newline_type")
                    .selected_text(&state.ui.newline_type)
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.ui.newline_type, "\\r\\n".into(), "\\r\\n");
                        ui.selectable_value(&mut state.ui.newline_type, "\\n".into(), "\\n");
                        ui.selectable_value(&mut state.ui.newline_type, "\\r".into(), "\\r");
                    });
            }
        });

        ui.add_space(6.0);

        let trimmed_len = state.ui.send_text.trim().len();
        let hex_validation = if state.ui.send_hex {
            Some(validate_hex_input(&state.ui.send_text))
        } else {
            None
        };
        let has_input = trimmed_len > 0;
        let text_send_len = state.ui.send_text.len()
            + if !state.ui.send_hex && state.ui.send_with_newline {
                match state.ui.newline_type.as_str() {
                    "\\n" | "\\r" => 1,
                    _ => 2,
                }
            } else {
                0
            };
        let input_valid = match hex_validation {
            Some(Ok(bytes)) => bytes > 0,
            Some(Err(_)) => false,
            None => has_input,
        };
        let can_send = link_ready && input_valid;
        let send_tip = if !link_ready {
            if connecting {
                if lang == Language::Chinese {
                    "连接仍在进行中，请稍候。"
                } else {
                    "Connection is still in progress."
                }
            } else if active_status.is_error() {
                if lang == Language::Chinese {
                    "链路错误，请打开连接管理查看状态。"
                } else {
                    "Link error; open Connections to review the status."
                }
            } else if lang == Language::Chinese {
                "没有可用链路，请先在连接管理中建立连接。"
            } else {
                "No active link. Connect in Connections first."
            }
        } else if let Some(Err(err)) = hex_validation {
            err.message(lang)
        } else if !has_input {
            if lang == Language::Chinese {
                "请输入要发送的数据。"
            } else {
                "Enter data to send."
            }
        } else if lang == Language::Chinese {
            "按 Enter 或点击发送。"
        } else {
            "Press Enter or click Send."
        };

        ui.horizontal_wrapped(|ui| {
            let hint = if state.ui.send_hex {
                Tr::hex_hint(lang)
            } else {
                Tr::type_to_send(lang)
            };
            let response = ui.add(
                TextEdit::singleline(&mut state.ui.send_text)
                    .desired_width((ui.available_width() - 110.0).max(280.0))
                    .hint_text(hint),
            );

            let enter_pressed =
                response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            let send_btn = ui.add_enabled(
                can_send,
                egui::Button::new(RichText::new(Tr::send(lang)).size(13.0)),
            );
            let send_btn = if can_send {
                send_btn.on_hover_text(send_tip)
            } else {
                send_btn.on_disabled_hover_text(send_tip)
            };

            if send_btn.clicked() || (enter_pressed && can_send) {
                send_data(state);
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if !link_ready {
                if connecting {
                    ui.spinner();
                }
                ui.label(
                    RichText::new(send_tip)
                        .size(11.5)
                        .color(if active_status.is_error() {
                            theme.status_error
                        } else {
                            theme.status_warn
                        }),
                );
                if ui
                    .small_button(if lang == Language::Chinese {
                        "打开连接管理"
                    } else {
                        "Open Connections"
                    })
                    .clicked()
                {
                    state.active_tab = ActiveTab::Connections;
                }
            } else if let Some(Err(err)) = hex_validation {
                ui.label(
                    RichText::new(format!("HEX: {}", err.message(lang)))
                        .size(11.5)
                        .color(theme.status_error),
                );
            } else if !has_input {
                ui.label(
                    RichText::new(if lang == Language::Chinese {
                        "等待输入；发送按钮在输入有效后启用。"
                    } else {
                        "Waiting for input; Send enables when the buffer is valid."
                    })
                    .size(11.5)
                    .color(theme.text_muted),
                );
            } else if let Some(Ok(bytes)) = hex_validation {
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        if lang == Language::Chinese {
                            "将发送"
                        } else {
                            "Will send"
                        },
                        format_bytes_short(bytes as u64)
                    ))
                    .size(11.5)
                    .color(theme.text_secondary),
                );
            } else {
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        if lang == Language::Chinese {
                            "将发送"
                        } else {
                            "Will send"
                        },
                        format_bytes_short(text_send_len as u64)
                    ))
                    .size(11.5)
                    .color(theme.text_secondary),
                );
            }
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Quick:");
            for quick in [
                state.ui.quick_cmd_1.clone(),
                state.ui.quick_cmd_2.clone(),
                state.ui.quick_cmd_3.clone(),
            ] {
                if quick.trim().is_empty() {
                    continue;
                }
                let quick_hex_ok = !state.ui.send_hex || validate_hex_input(&quick).is_ok();
                let quick_enabled = link_ready && quick_hex_ok;
                let quick_btn = ui.add_enabled(quick_enabled, egui::Button::new(quick.as_str()));
                let quick_btn = if quick_enabled {
                    quick_btn
                } else if !link_ready {
                    quick_btn.on_disabled_hover_text(if lang == Language::Chinese {
                        "没有可用链路。"
                    } else {
                        "No active link."
                    })
                } else {
                    quick_btn.on_disabled_hover_text(if lang == Language::Chinese {
                        "快捷指令不是有效的 HEX 数据。"
                    } else {
                        "Quick command is not valid HEX."
                    })
                };
                if quick_btn.clicked() {
                    send_text_payload(state, &quick);
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Q1:");
            ui.add(TextEdit::singleline(&mut state.ui.quick_cmd_1).desired_width(120.0));
            ui.label("Q2:");
            ui.add(TextEdit::singleline(&mut state.ui.quick_cmd_2).desired_width(120.0));
            ui.label("Q3:");
            ui.add(TextEdit::singleline(&mut state.ui.quick_cmd_3).desired_width(120.0));
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let status = state.active_status();
            let (r, g, b) = status.color_rgb();
            ui.label(
                RichText::new(format!("{}", status))
                    .size(11.5)
                    .color(Color32::from_rgb(r, g, b)),
            );
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "TX: {} | RX: {} | Err: {}",
                    format_bytes_short(state.total_bytes_sent()),
                    format_bytes_short(state.total_bytes_received()),
                    state.total_errors()
                ))
                .size(11.5)
                .color(Color32::GRAY),
            );
            ui.separator();
            ui.label(
                RichText::new(format!("Link: {}", state.link_health_text()))
                    .size(11.5)
                    .color(Color32::GRAY),
            );
        });
    });
}

fn send_data(state: &mut AppState) {
    let lang = state.lang();
    let text = state.ui.send_text.clone();
    send_payload_internal(state, &text, lang);
}

fn send_text_payload(state: &mut AppState, text: &str) {
    let lang = state.lang();
    send_payload_internal(state, text, lang);
}

fn send_payload_internal(state: &mut AppState, text: &str, lang: crate::i18n::Language) {
    if text.is_empty() {
        return;
    }

    let data = if state.ui.send_hex {
        match validate_hex_input(text) {
            Ok(_) => parse_hex_string(text),
            Err(err) => {
                state.status_message = Tr::send_error(err.message(lang), lang);
                return;
            }
        }
    } else {
        let mut bytes = text.as_bytes().to_vec();
        if state.ui.send_with_newline {
            match state.ui.newline_type.as_str() {
                "\\r\\n" => bytes.extend_from_slice(b"\r\n"),
                "\\n" => bytes.push(b'\n'),
                "\\r" => bytes.push(b'\r'),
                _ => bytes.extend_from_slice(b"\r\n"),
            }
        }
        bytes
    };

    if data.is_empty() {
        return;
    }

    match state.send_data(&data) {
        Ok(()) => {
            state.status_message = Tr::sent_bytes(data.len(), lang);
        }
        Err(e) => {
            state.status_message = Tr::send_error(&e.to_string(), lang);
        }
    }
}

fn format_data_with_mode(data: &[u8], mode: DisplayMode) -> String {
    use std::fmt::Write;
    let mut buf = String::with_capacity(data.len() * 3);
    match mode {
        DisplayMode::Hex => {
            for (i, b) in data.iter().enumerate() {
                if i > 0 {
                    buf.push(' ');
                }
                let _ = write!(buf, "{:02X}", b);
            }
        }
        DisplayMode::Ascii => {
            buf.push_str(&String::from_utf8_lossy(data));
        }
        DisplayMode::Mixed => {
            for (i, b) in data.iter().enumerate() {
                if i > 0 {
                    buf.push(' ');
                }
                let _ = write!(buf, "{:02X}", b);
            }
            buf.push_str(" | ");
            for &b in data {
                if b.is_ascii_graphic() || b == b' ' {
                    buf.push(b as char);
                } else {
                    buf.push('.');
                }
            }
        }
    }
    buf
}

pub(crate) fn format_bytes_short(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{}B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1}K", bytes as f64 / 1024.0)
    } else {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::DisplayMode;

    #[test]
    fn test_format_bytes_short_bytes() {
        assert_eq!(format_bytes_short(500), "500B");
    }

    #[test]
    fn test_format_bytes_short_kb() {
        assert_eq!(format_bytes_short(1024), "1.0K");
    }

    #[test]
    fn test_format_bytes_short_mb() {
        assert_eq!(format_bytes_short(1048576), "1.0M");
    }

    #[test]
    fn test_format_bytes_short_zero() {
        assert_eq!(format_bytes_short(0), "0B");
    }

    #[test]
    fn test_format_bytes_short_boundary() {
        assert_eq!(format_bytes_short(1023), "1023B");
        assert_eq!(format_bytes_short(1024), "1.0K");
        assert_eq!(format_bytes_short(1048575), "1024.0K");
        assert_eq!(format_bytes_short(1048576), "1.0M");
    }

    #[test]
    fn test_format_data_hex() {
        let result = format_data_with_mode(&[0x48, 0x65], DisplayMode::Hex);
        assert!(result.contains("48") || result.contains("65"));
    }

    #[test]
    fn test_format_data_ascii() {
        let result = format_data_with_mode(&[0x48, 0x65], DisplayMode::Ascii);
        assert!(result.contains("He"));
    }

    #[test]
    fn test_format_data_hex_empty() {
        let result = format_data_with_mode(&[], DisplayMode::Hex);
        assert!(result.is_empty());
    }

    #[test]
    fn test_format_data_mixed() {
        let result = format_data_with_mode(&[0x48, 0x65, 0x6C], DisplayMode::Mixed);
        // Mixed mode should show both hex and ASCII
        assert!(!result.is_empty());
    }

    #[test]
    fn test_format_data_ascii_non_printable() {
        // Non-printable bytes should be handled gracefully
        let result = format_data_with_mode(&[0x00, 0x01, 0xFF], DisplayMode::Ascii);
        assert!(!result.is_empty());
    }

    #[test]
    fn validate_hex_accepts_spaces_commas_and_prefix() {
        assert_eq!(validate_hex_input("AA 01 ff"), Ok(3));
        assert_eq!(validate_hex_input("0xAA,BB"), Ok(2));
        assert_eq!(validate_hex_input(" 0X0A "), Ok(1));
        assert_eq!(
            parse_hex_string("0xAA,BB"),
            vec![0xAA, 0xBB],
            "validator and parser must agree on accepted input"
        );
    }

    #[test]
    fn validate_hex_rejects_empty_and_malformed() {
        assert_eq!(validate_hex_input(""), Err(HexInputError::Empty));
        assert_eq!(validate_hex_input("   "), Err(HexInputError::Empty));
        assert_eq!(validate_hex_input("0x"), Err(HexInputError::Empty));
        assert_eq!(validate_hex_input("A"), Err(HexInputError::OddDigitCount));
        assert_eq!(validate_hex_input("AAA"), Err(HexInputError::OddDigitCount));
        assert_eq!(
            validate_hex_input("GG"),
            Err(HexInputError::InvalidCharacter)
        );
        assert_eq!(
            validate_hex_input("AA ZZ"),
            Err(HexInputError::InvalidCharacter)
        );
    }

    #[test]
    fn hex_error_messages_are_bilingual() {
        for err in [
            HexInputError::Empty,
            HexInputError::OddDigitCount,
            HexInputError::InvalidCharacter,
        ] {
            assert!(!err.message(Language::English).is_empty());
            assert!(!err.message(Language::Chinese).is_empty());
        }
    }
}
