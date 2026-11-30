use crate::app::AppState;
use crate::i18n::{Language, Tr};
use crate::models::canopen::{
    analyze_canopen_frame, analyze_ecat_coe_frame, build_heartbeat_producer_sdo, build_nmt,
    build_pdo, canopen_id_role, decode_emcy, decode_heartbeat_state, ecat_state_name,
    fd_len_to_dlc, is_fd_valid_len, object_dict_name, preset_pdo_configs, CanProtocolType,
    CanStdFrame, CanopenSdoRequest, EcatCoeSdoRequest, MultiProtocolFrame, NmtCommand, PdoConfig,
    PdoDirection, SdoAction,
};
use crate::models::packet::{bytes_to_hex, parse_hex_string};
use crate::models::ConnectionType;
use crate::views::ui_kit::{page_header, settings_card};
use egui::{self, Color32, RichText, Ui};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    page_header(ui, "CAN 多协议工具 / Multi-Protocol CAN Tools", "canopen");

    settings_card(ui, |ui| {
        ui.label(
            RichText::new(if state.lang() == Language::Chinese {
                "软件仿真模式：CAN/CAN FD 帧只写入本地帧记录器与日志，不驱动物理 CAN 控制器。"
            } else {
                "Software simulation: CAN/CAN FD frames are recorded locally and logged; no physical CAN controller is driven."
            })
            .color(theme.status_warn),
        );
    });

    settings_card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("协议 / Protocol").strong().size(13.0));
            let protos = CanProtocolType::all();
            state.ui.canopen_protocol_idx = state.ui.canopen_protocol_idx.min(protos.len() - 1);
            for (i, p) in protos.iter().enumerate() {
                let selected = state.ui.canopen_protocol_idx == i;
                let color = if selected {
                    theme.accent_blue
                } else {
                    theme.border
                };
                egui::Frame::NONE
                    .fill(if selected {
                        theme.bg_input
                    } else {
                        theme.bg_dark
                    })
                    .stroke(egui::Stroke::new(
                        if selected { 2.0_f32 } else { 1.0_f32 },
                        color,
                    ))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(14, 5))
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::Label::new(
                                    RichText::new(p.label()).strong().size(12.0).color(
                                        if selected {
                                            theme.status_info
                                        } else {
                                            theme.text_secondary
                                        },
                                    ),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            state.ui.canopen_protocol_idx = i;
                        }
                    });
            }
        });
    });
    ui.add_space(4.0);

    let active_proto = CanProtocolType::all()[state.ui.canopen_protocol_idx];

    match active_proto {
        CanProtocolType::Standard => show_canopen_standard(ui, state),
        CanProtocolType::Fd => show_can_fd(ui, state),
        CanProtocolType::EtherCatCoE => show_ethercat_coe(ui, state),
    }
}

// CAN FD 专用页面
fn show_can_fd(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    let theme = state.theme.clone();
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_fd_builder(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.label("CAN ID:");
            let id_ok = parse_u32_text(&state.ui.canopen_analyze_cobid_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_analyze_cobid_text,
                100.0,
                id_ok,
                "",
                num_warn(lang),
                &theme,
            );
            ui.checkbox(
                &mut state.ui.can_extended,
                bi(lang, "29-bit Extended", "29 位扩展帧"),
            );
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(bi(lang, "FD Data (max 64B):", "FD 数据 (最大 64B):"));
            let fd_ok = hex_text_ok(&state.ui.canopen_fd_data_text);
            flagged_edit(
                ui,
                &mut state.ui.canopen_fd_data_text,
                500.0,
                fd_ok,
                "00 01 02 ... up to 64 bytes",
                hex_warn(lang),
                &theme,
            );
        });

        let fd_data = parse_hex_string(&state.ui.canopen_fd_data_text);
        let can_id = parse_u32_text(&state.ui.canopen_analyze_cobid_text).unwrap_or(0x100);
        let frame = CanStdFrame::new_fd(can_id, &fd_data, state.ui.can_extended);

        let valid_len = is_fd_valid_len(fd_data.len());
        let dlc_code = fd_len_to_dlc(fd_data.len());

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            draw_pdo_badge(ui, "CAN FD", true);
            draw_pdo_badge(ui, &format!("DLC={}", dlc_code), true);
            draw_pdo_badge(ui, &format!("{}B", fd_data.len()), true);
            draw_pdo_badge(
                ui,
                if valid_len { "VALID LEN" } else { "PAD NEEDED" },
                valid_len,
            );
            if frame.is_extended {
                draw_pdo_badge(ui, "EXT 29-bit", true);
            }
        });

        ui.label(
            RichText::new(format!(
                "ID: 0x{:X}  DLC_code: {}  Payload: {} bytes  BRS: {}",
                frame.can_id,
                dlc_code,
                fd_data.len(),
                frame.brs
            ))
            .monospace()
            .color(theme.rx_color),
        );

        // FD DLC 映射表
        ui.add_space(4.0);
        egui::CollapsingHeader::new(bi(lang, "CAN FD DLC Mapping", "CAN FD DLC 映射表")).show(
            ui,
            |ui| {
                egui::Grid::new("fd_dlc_table")
                    .num_columns(2)
                    .spacing([12.0, 3.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("DLC Code").strong());
                        ui.label(RichText::new("Payload Length").strong());
                        ui.end_row();
                        for dlc in 0..=15u8 {
                            let len = crate::models::canopen::fd_dlc_to_len(dlc);
                            let current = dlc_code == dlc;
                            let color = if current {
                                theme.data_positive
                            } else {
                                theme.text_secondary
                            };
                            ui.label(RichText::new(format!("{}", dlc)).monospace().color(color));
                            ui.label(
                                RichText::new(format!("{} bytes", len))
                                    .monospace()
                                    .color(color),
                            );
                            ui.end_row();
                        }
                    });
            },
        );

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(bi(lang, "Send CAN FD", "发送 CAN FD")).clicked() {
                let mp = MultiProtocolFrame::can_fd_pdo(can_id as u16, &fd_data);
                let data = mp.to_bytes();
                send_canopen_frame(state, "CAN_FD", can_id as u16, &data);
            }
            if ui.button(bi(lang, "Copy Frame", "复制帧")).clicked() {
                ui.ctx().copy_text(format!(
                    "FD ID=0x{:X} DLC={} DATA={}",
                    frame.can_id,
                    dlc_code,
                    bytes_to_hex(&fd_data)
                ));
            }
        });
    });

    ui.add_space(8.0);

    // CANopen-over-FD: reuse standard tools with FD badge
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(bi(
                lang,
                "CANopen-over-FD Compatibility",
                "CANopen-over-FD 兼容模式",
            ))
            .strong()
            .size(14.0),
        );
        ui.label(bi(
            lang,
            "CAN FD frames stay compatible with standard CANopen (COB-ID <= 0x7FF; payloads <= 8B fall back to CAN 2.0 semantics)",
            "CAN FD 帧可兼容标准 CANopen 协议（COB-ID ≤ 0x7FF, 数据 ≤ 8B 时自动降级为 CAN 2.0 语义）",
        ));
        ui.label(bi(
            lang,
            "FD payloads beyond 8 bytes can carry extended PDO mapping (e.g. CiA 1301 FD Profile)",
            "超过 8 字节的 FD 载荷可用于扩展 PDO 映射（如 CiA 1301 FD Profile）",
        ));
    });
}

// EtherCAT CoE 专用页面
fn show_ethercat_coe(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    let theme = state.theme.clone();
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_ecat_sdo_tool(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.label("Slave Address:");
            let addr_ok = parse_u16_text(&state.ui.canopen_node_id_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_node_id_text,
                70.0,
                addr_ok,
                "",
                num_warn(lang),
                &theme,
            );
            ui.label("OD Index:");
            let idx_ok = parse_u16_text(&state.ui.canopen_index_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_index_text,
                90.0,
                idx_ok,
                "",
                num_warn(lang),
                &theme,
            );
            ui.label("Sub:");
            let sub_ok = parse_u8_text(&state.ui.canopen_subidx_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_subidx_text,
                60.0,
                sub_ok,
                "",
                num_warn(lang),
                &theme,
            );
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Payload:");
            let payload_ok = hex_text_ok(&state.ui.canopen_payload_text);
            flagged_edit(
                ui,
                &mut state.ui.canopen_payload_text,
                210.0,
                payload_ok,
                "06 00",
                hex_warn(lang),
                &theme,
            );
            ui.checkbox(&mut state.ui.canopen_ecat_write, "Write (Download)");
        });

        let slave_addr = parse_u16_text(&state.ui.canopen_node_id_text).unwrap_or(1);
        let idx = parse_u16_text(&state.ui.canopen_index_text).unwrap_or(0x6040);
        let sub = parse_u8_text(&state.ui.canopen_subidx_text).unwrap_or(0);
        let payload = parse_hex_string(&state.ui.canopen_payload_text);

        let req = EcatCoeSdoRequest {
            slave_addr,
            index: idx,
            sub_index: sub,
            data: payload.clone(),
            is_write: state.ui.canopen_ecat_write,
        };
        let coe_frame = req.build_coe_frame();

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            draw_pdo_badge(ui, "EtherCAT", true);
            draw_pdo_badge(ui, "CoE", true);
            draw_pdo_badge(
                ui,
                if state.ui.canopen_ecat_write {
                    "WRITE"
                } else {
                    "READ"
                },
                true,
            );
        });

        ui.label(
            RichText::new(&coe_frame.summary)
                .monospace()
                .color(theme.rx_color),
        );
        ui.label(
            RichText::new(format!(
                "OD: {} (0x{:04X}:{:02X})",
                object_dict_name(idx, sub),
                idx,
                sub
            ))
            .color(theme.status_info),
        );

        // 帧内容预览
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "MBX Header: {}  CoE Data: {}",
                bytes_to_hex(&coe_frame.mailbox_header),
                bytes_to_hex(&coe_frame.coe_data)
            ))
            .monospace()
            .size(10.5)
            .color(theme.text_secondary),
        );

        ui.horizontal_wrapped(|ui| {
            if ui
                .button(bi(lang, "Send CoE SDO", "发送 CoE SDO"))
                .clicked()
            {
                let mp = MultiProtocolFrame::ecat_coe_sdo(
                    slave_addr,
                    idx,
                    sub,
                    &payload,
                    state.ui.canopen_ecat_write,
                );
                let data = mp.to_bytes();
                send_canopen_frame(state, "ECAT_CoE", slave_addr, &data);
            }
            if ui.button(bi(lang, "Copy Frame", "复制帧")).clicked() {
                let mut full = coe_frame.mailbox_header.clone();
                full.extend_from_slice(&coe_frame.coe_data);
                ui.ctx().copy_text(bytes_to_hex(&full));
            }
        });
    });

    ui.add_space(8.0);

    // EtherCAT CoE 帧分析器
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_frame_analyzer(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Mailbox + CoE HEX:");
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.canopen_ecat_analyze_hex)
                    .desired_width(500.0)
                    .hint_text("MBX header + CoE data"),
            );
        });

        let analyze_data = parse_hex_string(&state.ui.canopen_ecat_analyze_hex);
        if !analyze_data.is_empty() {
            let analysis = analyze_ecat_coe_frame(&analyze_data);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                draw_pdo_badge(ui, "EtherCAT", true);
                draw_pdo_badge(
                    ui,
                    if analysis.valid {
                        Tr::valid_label(state.lang())
                    } else {
                        Tr::invalid_label(state.lang())
                    },
                    analysis.valid,
                );
            });
            ui.label(
                RichText::new(&analysis.summary)
                    .monospace()
                    .size(11.5)
                    .color(theme.status_info),
            );

            if !analysis.fields.is_empty() {
                let field_colors = [
                    theme.tx_color,
                    theme.rx_color,
                    theme.accent_gold,
                    theme.accent_purple,
                    theme.data_negative,
                ];
                egui::Grid::new("ecat_coe_fields")
                    .num_columns(4)
                    .spacing([10.0, 3.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("■").strong());
                        ui.label(RichText::new("Field").strong());
                        ui.label(RichText::new("Raw").strong());
                        ui.label(RichText::new("Decoded").strong());
                        ui.end_row();
                        for f in &analysis.fields {
                            let color = field_colors[f.color_idx as usize % field_colors.len()];
                            ui.label(RichText::new("■").color(color));
                            ui.label(RichText::new(&f.name).size(10.5).color(color));
                            ui.label(RichText::new(&f.raw_hex).monospace().size(10.5));
                            ui.label(
                                RichText::new(&f.decoded)
                                    .size(10.5)
                                    .color(theme.text_secondary),
                            );
                            ui.end_row();
                        }
                    });
            }
        }
    });

    ui.add_space(8.0);

    // EtherCAT 状态机参考
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_ecat_state_machine(state.lang()))
                .strong()
                .size(14.0),
        );
        ui.add_space(4.0);
        egui::Grid::new("ecat_states")
            .num_columns(3)
            .spacing([14.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("Code").strong());
                ui.label(RichText::new("State").strong());
                ui.label(RichText::new("Description").strong());
                ui.end_row();
                for &code in &[1u8, 2, 3, 4, 8] {
                    ui.label(RichText::new(format!("0x{:02X}", code)).monospace());
                    ui.label(ecat_state_name(code));
                    let desc = match code {
                        1 => bi(lang, "Init: no PDO exchange", "初始化，无 PDO 交换"),
                        2 => bi(lang, "Pre-Op: SDO available, no PDI", "可配置 SDO，无 PDI"),
                        3 => bi(lang, "Boot: firmware update mode", "固件更新模式"),
                        4 => bi(
                            lang,
                            "Safe-Op: PDO active, safe outputs",
                            "PDO 激活，输出安全值",
                        ),
                        8 => bi(
                            lang,
                            "Op: full real-time PDO exchange",
                            "完全运行，实时 PDO 交换",
                        ),
                        _ => "",
                    };
                    ui.label(desc);
                    ui.end_row();
                }
            });
    });

    // Shared OD browser
    ui.add_space(8.0);
    show_od_browser(ui, state);
}

// 标准 CANopen (CAN 2.0) 页面
fn show_canopen_standard(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    let theme = state.theme.clone();
    let node_id = parse_u8_text(&state.ui.canopen_node_id_text)
        .unwrap_or(1)
        .clamp(1, 127);
    let sdo_index = parse_u16_text(&state.ui.canopen_index_text).unwrap_or(0x1000);
    let sdo_subidx = parse_u8_text(&state.ui.canopen_subidx_text).unwrap_or(0);
    let heartbeat_ms = state
        .ui
        .canopen_heartbeat_ms_text
        .trim()
        .parse::<u16>()
        .unwrap_or(1000);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new("网络总览 / Network Overview")
                .strong()
                .size(15.0),
        );
        ui.add_space(6.0);

        let node_ratio = node_id as f32 / 127.0;
        let can_entries = state
            .log
            .log_entries
            .iter()
            .filter(|e| e.channel.to_ascii_lowercase().contains("can"))
            .count();
        let health_ratio = if can_entries == 0 {
            1.0
        } else {
            (1.0 - (state.conn.can.dropped_frames as f32 / can_entries as f32)).clamp(0.0, 1.0)
        };

        draw_meter(
            ui,
            "Node ID Density",
            node_ratio,
            format!("Node {} / 127", node_id),
            true,
        );
        draw_meter(
            ui,
            "Bus Health",
            health_ratio,
            format!(
                "Dropped {} / {}",
                state.conn.can.dropped_frames, can_entries
            ),
            true,
        );
        draw_meter(
            ui,
            "Heartbeat Target",
            (heartbeat_ms as f32 / 5000.0).clamp(0.0, 1.0),
            format!("{} ms", heartbeat_ms),
            false,
        );

        ui.add_space(6.0);
        draw_id_map(ui, node_id, lang, &theme);
    });

    ui.add_space(8.0);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_nmt_control(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Node ID:");
            let node_ok = parse_u8_text(&state.ui.canopen_node_id_text)
                .is_some_and(|v| (1..=127).contains(&v));
            flagged_edit(
                ui,
                &mut state.ui.canopen_node_id_text,
                70.0,
                node_ok,
                "",
                num_warn(lang),
                &theme,
            );

            let cmds = NmtCommand::all();
            state.ui.canopen_nmt_cmd_idx = state.ui.canopen_nmt_cmd_idx.min(cmds.len() - 1);
            let cmd = cmds[state.ui.canopen_nmt_cmd_idx];
            egui::ComboBox::from_id_salt("canopen_nmt_cmd")
                .selected_text(format!("{}", cmd))
                .width(300.0)
                .show_ui(ui, |ui| {
                    for (i, c) in cmds.iter().enumerate() {
                        ui.selectable_value(&mut state.ui.canopen_nmt_cmd_idx, i, format!("{}", c));
                    }
                });

            let frame = build_nmt(node_id, cmd);
            if ui.button(bi(lang, "Send NMT", "发送 NMT")).clicked() {
                send_canopen_frame(state, "NMT", frame.cob_id, &frame.data);
            }
            if ui.button(bi(lang, "Copy", "复制")).clicked() {
                ui.ctx().copy_text(format!(
                    "ID={:#05X} DATA={}",
                    frame.cob_id,
                    bytes_to_hex(&frame.data)
                ));
            }
        });

        let preview = build_nmt(node_id, NmtCommand::all()[state.ui.canopen_nmt_cmd_idx]);
        ui.label(
            RichText::new(format!(
                "COB-ID: {:#05X} ({})   DATA: {}",
                preview.cob_id,
                canopen_id_role(preview.cob_id),
                bytes_to_hex(&preview.data)
            ))
            .monospace()
            .color(Color32::from_rgb(120, 230, 160)),
        );
    });

    ui.add_space(8.0);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_sdo_client(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            let actions = SdoAction::all();
            state.ui.canopen_sdo_action_idx =
                state.ui.canopen_sdo_action_idx.min(actions.len() - 1);
            let action = actions[state.ui.canopen_sdo_action_idx];

            egui::ComboBox::from_id_salt("canopen_sdo_action")
                .selected_text(format!("{}", action))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (i, a) in actions.iter().enumerate() {
                        ui.selectable_value(
                            &mut state.ui.canopen_sdo_action_idx,
                            i,
                            format!("{}", a),
                        );
                    }
                });

            ui.label("Index:");
            let idx_ok = parse_u16_text(&state.ui.canopen_index_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_index_text,
                90.0,
                idx_ok,
                "",
                num_warn(lang),
                &theme,
            );
            ui.label("Sub:");
            let sub_ok = parse_u8_text(&state.ui.canopen_subidx_text).is_some();
            flagged_edit(
                ui,
                &mut state.ui.canopen_subidx_text,
                60.0,
                sub_ok,
                "",
                num_warn(lang),
                &theme,
            );
            ui.label("Payload:");
            let payload_ok = hex_text_ok(&state.ui.canopen_payload_text);
            flagged_edit(
                ui,
                &mut state.ui.canopen_payload_text,
                210.0,
                payload_ok,
                "11 22 33 44",
                hex_warn(lang),
                &theme,
            );
        });

        let payload = parse_hex_string(&state.ui.canopen_payload_text);
        let req = CanopenSdoRequest {
            node_id,
            action: SdoAction::all()[state.ui.canopen_sdo_action_idx],
            index: sdo_index,
            sub_index: sdo_subidx,
            payload,
        };
        let frame = req.build();

        ui.add_space(6.0);
        draw_sdo_bits(ui, frame.data[0], lang, &theme);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "COB-ID: {:#05X} ({})   DATA: {}",
                    frame.cob_id,
                    canopen_id_role(frame.cob_id),
                    bytes_to_hex(&frame.data)
                ))
                .monospace()
                .color(theme.rx_color),
            );
        });
        ui.label(
            RichText::new(format!(
                "OD: {} ({:#06X}:{:#04X})",
                object_dict_name(sdo_index, sdo_subidx),
                sdo_index,
                sdo_subidx
            ))
            .color(theme.status_info),
        );

        ui.horizontal_wrapped(|ui| {
            if ui.button(bi(lang, "Send SDO", "发送 SDO")).clicked() {
                send_canopen_frame(state, "SDO", frame.cob_id, &frame.data);
            }
            if ui.button(bi(lang, "Copy SDO", "复制 SDO")).clicked() {
                ui.ctx().copy_text(format!(
                    "ID={:#05X} DATA={}",
                    frame.cob_id,
                    bytes_to_hex(&frame.data)
                ));
            }
        });
    });

    ui.add_space(8.0);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_pdo_hb_emcy(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(8.0);

        egui::Grid::new("canopen_pdo_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("PDO COB-ID:");
                let cobid_ok = parse_u16_text(&state.ui.canopen_pdo_cobid_text).is_some();
                flagged_edit(
                    ui,
                    &mut state.ui.canopen_pdo_cobid_text,
                    100.0,
                    cobid_ok,
                    "",
                    num_warn(lang),
                    &theme,
                );
                ui.end_row();

                ui.label("PDO Data:");
                let data_ok = hex_text_ok(&state.ui.canopen_pdo_data_text);
                flagged_edit(
                    ui,
                    &mut state.ui.canopen_pdo_data_text,
                    320.0,
                    data_ok,
                    "01 02 03 04 05 06 07 08",
                    hex_warn(lang),
                    &theme,
                );
                ui.end_row();

                ui.label("Heartbeat(ms):");
                let hb_ok = state
                    .ui
                    .canopen_heartbeat_ms_text
                    .trim()
                    .parse::<u16>()
                    .is_ok();
                flagged_edit(
                    ui,
                    &mut state.ui.canopen_heartbeat_ms_text,
                    100.0,
                    hb_ok,
                    "",
                    num_warn(lang),
                    &theme,
                );
                ui.end_row();
            });

        let pdo_cob_id = parse_u16_text(&state.ui.canopen_pdo_cobid_text).unwrap_or(0x180);
        let pdo_data = parse_hex_string(&state.ui.canopen_pdo_data_text);
        let pdo = build_pdo(pdo_cob_id, &pdo_data);
        let hb = build_heartbeat_producer_sdo(node_id, heartbeat_ms);

        draw_meter(
            ui,
            "PDO Payload Utilization",
            (pdo.data.len() as f32 / 8.0).clamp(0.0, 1.0),
            format!("{} / 8 bytes", pdo.data.len()),
            true,
        );

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "PDO => ID {:#05X} ({}) DATA {}",
                    pdo.cob_id,
                    canopen_id_role(pdo.cob_id),
                    bytes_to_hex(&pdo.data)
                ))
                .monospace(),
            );
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(bi(lang, "Send PDO", "发送 PDO")).clicked() {
                send_canopen_frame(state, "PDO", pdo.cob_id, &pdo.data);
            }
            if ui
                .button(bi(
                    lang,
                    "Send Heartbeat Config (SDO 0x1017)",
                    "发送 Heartbeat 配置(SDO 0x1017)",
                ))
                .clicked()
            {
                send_canopen_frame(state, "HB_CFG", hb.cob_id, &hb.data);
            }
        });

        ui.separator();
        ui.label(
            RichText::new(bi(lang, "EMCY / Heartbeat Decode", "EMCY / Heartbeat 解码")).strong(),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Decode HEX:");
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.canopen_decode_input)
                    .desired_width(360.0)
                    .hint_text("80 00 01 00 00 00 00 00"),
            );
        });

        let decode_bytes = parse_hex_string(&state.ui.canopen_decode_input);
        if let Some((err, reg, class_name)) = decode_emcy(&decode_bytes) {
            draw_status_chip(
                ui,
                &format!("EMCY: 0x{:04X} [{}] ERR_REG=0x{:02X}", err, class_name, reg),
                false,
            );
        }
        if let Some(state_code) = decode_bytes.first() {
            draw_status_chip(
                ui,
                &format!(
                    "Heartbeat State: {} (0x{:02X})",
                    decode_heartbeat_state(*state_code),
                    state_code
                ),
                true,
            );
        }
    });

    ui.add_space(8.0);

    // PDO 映射管理器
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_pdo_mapper(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            if ui
                .button(bi(lang, "Load CiA 402 Preset", "加载 CiA 402 预设"))
                .clicked()
            {
                state.protocol.canopen_pdo_configs = preset_pdo_configs();
                state
                    .protocol
                    .canopen_log
                    .push("[INFO] Loaded CiA 402 preset PDO configs".into());
            }
            if ui.button(bi(lang, "Add PDO", "新增 PDO")).clicked() {
                let pdo_count = state.protocol.canopen_pdo_configs.len();
                let new_pdo = PdoConfig {
                    name: format!("PDO{}", pdo_count + 1),
                    node_id,
                    cob_id: if pdo_count.is_multiple_of(2) {
                        0x180 + node_id as u16 + (pdo_count as u16 / 2) * 0x100
                    } else {
                        0x200 + node_id as u16 + (pdo_count as u16 / 2) * 0x100
                    },
                    ..PdoConfig::default()
                };
                state.protocol.canopen_pdo_configs.push(new_pdo);
            }
            if ui.button(bi(lang, "Export JSON", "导出 JSON")).clicked() {
                if let Ok(json) = serde_json::to_string_pretty(&state.protocol.canopen_pdo_configs)
                {
                    ui.ctx().copy_text(json);
                    state.status_message = "PDO configs exported to clipboard".into();
                    state
                        .protocol
                        .canopen_log
                        .push("[INFO] PDO configs exported to clipboard".into());
                }
            }
            if ui
                .button(bi(lang, "Import JSON from Clipboard", "从剪贴板导入 JSON"))
                .clicked()
            {
                // 使用 decode_input 字段临时存放
                if let Ok(configs) =
                    serde_json::from_str::<Vec<PdoConfig>>(&state.ui.canopen_decode_input)
                {
                    let count = configs.len();
                    state.protocol.canopen_pdo_configs = configs;
                    state.status_message = format!("Imported {} PDO configs", count);
                    state
                        .protocol
                        .canopen_log
                        .push(format!("[INFO] Imported {} PDO configs from input", count));
                } else if let Some(config) = PdoConfig::from_json(&state.ui.canopen_decode_input) {
                    state.protocol.canopen_pdo_configs.push(config);
                    state.status_message = "Imported 1 PDO config".into();
                }
            }
        });

        ui.add_space(6.0);

        // PDO 列表
        let mut remove_idx = None;
        let mut send_commands: Vec<(String, u16, Vec<u8>)> = Vec::new();
        let pdo_count = state.protocol.canopen_pdo_configs.len();

        for pdo_idx in 0..pdo_count {
            let pdo = &state.protocol.canopen_pdo_configs[pdo_idx];
            let total_bits = pdo.total_bits();
            let total_bytes = pdo.total_bytes();
            let dir_color = if pdo.direction == PdoDirection::Transmit {
                theme.tx_color
            } else {
                theme.rx_color
            };
            let pdo_name = pdo.name.clone();
            let pdo_cob_id = pdo.cob_id;
            let pdo_node_id = pdo.node_id;
            let pdo_enabled = pdo.enabled;
            let mappings_empty = pdo.mappings.is_empty();
            let mappings_count = pdo.mappings.len();

            egui::Frame::NONE
                .fill(theme.bg_dark)
                .stroke(egui::Stroke::new(1.0_f32, theme.border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}  ",
                                state.protocol.canopen_pdo_configs[pdo_idx].direction
                            ))
                            .color(dir_color)
                            .strong(),
                        );
                        ui.label(RichText::new(&pdo_name).strong().size(12.5));
                        ui.separator();
                        ui.label(
                            RichText::new(format!("COB-ID: 0x{:03X}", pdo_cob_id))
                                .monospace()
                                .color(theme.text_secondary),
                        );
                        ui.label(RichText::new(format!("Node: {}", pdo_node_id)).monospace());
                        ui.label(
                            RichText::new(format!("{}b / {}B", total_bits, total_bytes))
                                .monospace(),
                        );
                        let valid = total_bytes <= 8;
                        draw_pdo_badge(ui, if valid { "OK" } else { "OVERFLOW" }, valid);
                        if pdo_enabled {
                            draw_pdo_badge(ui, "ENABLED", true);
                        } else {
                            draw_pdo_badge(ui, "DISABLED", false);
                        }
                    });

                    // 映射条目表
                    if !mappings_empty {
                        egui::Grid::new(format!("pdo_mapping_grid_{}", pdo_idx))
                            .num_columns(5)
                            .spacing([10.0, 3.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Signal").strong().size(10.5));
                                ui.label(RichText::new("Index:Sub").strong().size(10.5));
                                ui.label(RichText::new("Type").strong().size(10.5));
                                ui.label(RichText::new("Bits").strong().size(10.5));
                                ui.label(RichText::new("BitOffset").strong().size(10.5));
                                ui.end_row();

                                let mut bit_off = 0u32;
                                for m in &state.protocol.canopen_pdo_configs[pdo_idx].mappings {
                                    ui.label(
                                        RichText::new(&m.name).size(10.5).color(theme.status_info),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "0x{:04X}:{:02X}",
                                            m.index, m.sub_index
                                        ))
                                        .monospace()
                                        .size(10.5),
                                    );
                                    ui.label(RichText::new(format!("{}", m.data_type)).size(10.5));
                                    ui.label(
                                        RichText::new(format!("{}", m.bit_length))
                                            .monospace()
                                            .size(10.5),
                                    );
                                    ui.label(
                                        RichText::new(format!("{}", bit_off))
                                            .monospace()
                                            .size(10.5)
                                            .color(theme.text_muted),
                                    );
                                    ui.end_row();
                                    bit_off += m.bit_length as u32;
                                }
                            });
                    }

                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button(bi(lang, "Send", "发送")).clicked() {
                            let values: Vec<f64> = (0..mappings_count).map(|_| 0.0).collect();
                            let frame = state.protocol.canopen_pdo_configs[pdo_idx]
                                .build_from_values(&values);
                            send_commands.push((
                                format!("PDO/{}", pdo_name),
                                frame.cob_id,
                                frame.data,
                            ));
                        }
                        if ui.small_button(bi(lang, "Copy Frame", "复制帧")).clicked() {
                            let values: Vec<f64> = (0..mappings_count).map(|_| 0.0).collect();
                            let frame = state.protocol.canopen_pdo_configs[pdo_idx]
                                .build_from_values(&values);
                            ui.ctx().copy_text(format!(
                                "ID=0x{:03X} DATA={}",
                                frame.cob_id,
                                bytes_to_hex(&frame.data)
                            ));
                        }
                        if ui.small_button(bi(lang, "Delete", "删除")).clicked() {
                            remove_idx = Some(pdo_idx);
                        }
                    });
                });
            ui.add_space(3.0);
        }

        // 执行延迟的发送命令
        for (tag, cob_id, data) in send_commands {
            send_canopen_frame(state, &tag, cob_id, &data);
        }

        if let Some(idx) = remove_idx {
            if idx < state.protocol.canopen_pdo_configs.len() {
                state.protocol.canopen_pdo_configs.remove(idx);
            }
        }

        // PDO 段可视化
        if !state.protocol.canopen_pdo_configs.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("PDO Payload Map").strong().size(12.0));
            for pdo in &state.protocol.canopen_pdo_configs {
                if !pdo.enabled || pdo.mappings.is_empty() {
                    continue;
                }
                let total = pdo.total_bits().max(1) as f32;
                let desired = egui::vec2(ui.available_width().max(200.0), 12.0);
                let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, 2.0, theme.bg_medium);
                let colors = [
                    Color32::from_rgb(80, 170, 230),
                    Color32::from_rgb(100, 210, 140),
                    Color32::from_rgb(240, 180, 90),
                    Color32::from_rgb(190, 140, 240),
                    Color32::from_rgb(240, 130, 130),
                    Color32::from_rgb(130, 210, 210),
                ];
                let mut x = rect.left();
                for (i, m) in pdo.mappings.iter().enumerate() {
                    let w = rect.width() * (m.bit_length as f32 / total);
                    if w > 1.0 {
                        let r = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top()),
                            egui::vec2(w, rect.height()),
                        );
                        painter.rect_filled(r, 1.0, colors[i % colors.len()]);
                    }
                    x += w;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{} (0x{:03X})", pdo.name, pdo.cob_id))
                            .size(10.0)
                            .color(Color32::from_rgb(160, 170, 180)),
                    );
                    for (i, m) in pdo.mappings.iter().enumerate() {
                        ui.label(RichText::new("■").color(colors[i % colors.len()]));
                        ui.label(RichText::new(format!("{} {}b", m.name, m.bit_length)).size(9.5));
                    }
                });
            }
        }
    });

    ui.add_space(8.0);

    // PDO 数据解码器
    if !state.protocol.canopen_pdo_configs.is_empty() {
        settings_card(ui, |ui| {
            ui.label(
                RichText::new(Tr::canopen_pdo_decoder(state.lang()))
                    .strong()
                    .size(15.0),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("PDO Data HEX:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.ui.canopen_pdo_decode_hex)
                        .desired_width(360.0)
                        .hint_text(bi(lang, "e.g. E8 03 00 00 64 00", "例: E8 03 00 00 64 00")),
                );
            });

            let decode_data = parse_hex_string(&state.ui.canopen_pdo_decode_hex);
            if !decode_data.is_empty() {
                ui.add_space(4.0);
                for pdo in &state.protocol.canopen_pdo_configs {
                    if !pdo.enabled {
                        continue;
                    }
                    let values = pdo.decode_values(&decode_data);
                    if values.is_empty() {
                        continue;
                    }

                    egui::Frame::NONE
                        .fill(theme.bg_dark)
                        .stroke(egui::Stroke::new(1.0_f32, theme.border))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{} (0x{:03X})", pdo.name, pdo.cob_id))
                                    .strong()
                                    .size(11.5),
                            );
                            egui::Grid::new(format!("pdo_decode_{}", pdo.cob_id))
                                .num_columns(3)
                                .spacing([12.0, 2.0])
                                .show(ui, |ui| {
                                    for (name, display, _raw) in &values {
                                        ui.label(
                                            RichText::new(name).size(10.5).color(theme.status_info),
                                        );
                                        ui.label(
                                            RichText::new(display)
                                                .monospace()
                                                .size(11.0)
                                                .color(theme.rx_color),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    ui.add_space(3.0);
                }
            }
        });

        ui.add_space(8.0);
    }

    // CANopen 帧深度分析器
    settings_card(ui, |ui| {
        ui.label(
            RichText::new(Tr::canopen_frame_analyzer(state.lang()))
                .strong()
                .size(15.0),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("COB-ID:");
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.canopen_analyze_cobid_text)
                    .desired_width(80.0)
                    .hint_text("0x605"),
            );
            ui.label("Data HEX:");
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.canopen_analyze_data_text)
                    .desired_width(320.0)
                    .hint_text("40 00 10 01 00 00 00 00"),
            );
        });

        let analyze_cob_id = parse_u16_text(&state.ui.canopen_analyze_cobid_text).unwrap_or(0);
        let analyze_data = parse_hex_string(&state.ui.canopen_analyze_data_text);

        if analyze_cob_id > 0 && !analyze_data.is_empty() {
            let analysis = analyze_canopen_frame(analyze_cob_id, &analyze_data);
            ui.add_space(4.0);

            // 状态 badge
            ui.horizontal_wrapped(|ui| {
                draw_pdo_badge(ui, analysis.role, true);
                draw_pdo_badge(ui, &format!("Node {}", analysis.node_id), true);
                draw_pdo_badge(
                    ui,
                    if analysis.valid {
                        Tr::valid_label(state.lang())
                    } else {
                        Tr::invalid_label(state.lang())
                    },
                    analysis.valid,
                );
            });

            ui.label(
                RichText::new(&analysis.summary)
                    .monospace()
                    .size(11.5)
                    .color(theme.status_info),
            );

            // 着色 HEX 地图
            if !analysis.fields.is_empty() {
                let field_colors = [
                    theme.tx_color,
                    theme.rx_color,
                    theme.accent_gold,
                    theme.accent_purple,
                    theme.data_negative,
                ];

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("HEX│")
                            .monospace()
                            .size(10.5)
                            .color(theme.text_muted),
                    );
                    for (i, b) in analyze_data.iter().enumerate() {
                        let color = analysis
                            .fields
                            .iter()
                            .find(|f| i >= f.offset && i < f.offset + f.length)
                            .map(|f| field_colors[f.color_idx as usize % field_colors.len()])
                            .unwrap_or(theme.text_muted);
                        ui.label(
                            RichText::new(format!("{:02X}", b))
                                .monospace()
                                .size(11.5)
                                .color(color),
                        );
                    }
                });

                // Fields table
                egui::Grid::new("canopen_analyze_fields")
                    .num_columns(4)
                    .spacing([10.0, 3.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("■").strong());
                        ui.label(RichText::new("Field").strong());
                        ui.label(RichText::new("Raw").strong());
                        ui.label(RichText::new("Decoded").strong());
                        ui.end_row();

                        for f in &analysis.fields {
                            let color = field_colors[f.color_idx as usize % field_colors.len()];
                            ui.label(RichText::new("■").color(color));
                            ui.label(RichText::new(&f.name).size(10.5).color(color));
                            ui.label(RichText::new(&f.raw_hex).monospace().size(10.5));
                            ui.label(
                                RichText::new(&f.decoded)
                                    .size(10.5)
                                    .color(theme.text_secondary),
                            );
                            ui.end_row();
                        }
                    });
            }
        }
    });

    ui.add_space(8.0);
    show_od_browser(ui, state);
    show_canopen_log(ui, state);
}

fn show_od_browser(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    let sdo_index = parse_u16_text(&state.ui.canopen_index_text).unwrap_or(0x1000);
    let sdo_subidx = parse_u8_text(&state.ui.canopen_subidx_text).unwrap_or(0);

    settings_card(ui, |ui| {
        ui.label(
            RichText::new("增强对象字典 / Enhanced Object Dictionary")
                .strong()
                .size(15.0),
        );
        ui.add_space(8.0);

        let rows: &[(u16, u8)] = &[
            (0x1000, 0x00),
            (0x1001, 0x00),
            (0x1005, 0x00),
            (0x1006, 0x00),
            (0x1014, 0x00),
            (0x1017, 0x00),
            (0x1018, 0x00),
            (0x1018, 0x01),
            (0x1018, 0x02),
            (0x1018, 0x03),
            (0x1018, 0x04),
            (0x1400, 0x01),
            (0x1600, 0x00),
            (0x1800, 0x00),
            (0x1800, 0x01),
            (0x1800, 0x02),
            (0x1800, 0x05),
            (0x1A00, 0x00),
            (0x6040, 0x00),
            (0x6041, 0x00),
            (0x6060, 0x00),
            (0x6061, 0x00),
            (0x6064, 0x00),
            (0x606C, 0x00),
            (0x607A, 0x00),
        ];

        egui::Grid::new("canopen_od_grid")
            .num_columns(5)
            .spacing([14.0, 5.0])
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("Index").strong());
                ui.label(RichText::new("Sub").strong());
                ui.label(RichText::new("Name").strong());
                ui.label(RichText::new("Category").strong());
                ui.label(RichText::new("Target").strong());
                ui.end_row();

                for &(idx, sub) in rows {
                    let selected = idx == sdo_index && sub == sdo_subidx;
                    let category = if idx < 0x1000 {
                        "Reserved"
                    } else if idx < 0x2000 {
                        "Communication"
                    } else if idx < 0x6000 {
                        "Manufacturer"
                    } else {
                        "Device Profile"
                    };
                    let cat_color = match category {
                        "Communication" => theme.status_info,
                        "Device Profile" => theme.rx_color,
                        _ => theme.text_secondary,
                    };

                    ui.label(RichText::new(format!("0x{:04X}", idx)).monospace());
                    ui.label(RichText::new(format!("0x{:02X}", sub)).monospace());
                    ui.label(object_dict_name(idx, sub));
                    ui.label(RichText::new(category).size(10.5).color(cat_color));
                    if selected {
                        ui.colored_label(theme.data_positive, "◉ current");
                    } else {
                        ui.colored_label(Color32::GRAY, "○");
                    }
                    ui.end_row();
                }
            });
    });
}

fn show_canopen_log(ui: &mut Ui, state: &mut AppState) {
    let lang = state.lang();
    let theme = state.theme.clone();
    if !state.protocol.canopen_log.is_empty() {
        ui.add_space(8.0);
        settings_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(Tr::canopen_log_label(state.lang()))
                        .strong()
                        .size(15.0),
                );
                if ui.button(bi(lang, "Clear", "清空")).clicked() {
                    state.protocol.canopen_log.clear();
                }
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .show(ui, |ui| {
                    for line in state.protocol.canopen_log.iter().rev().take(80) {
                        ui.label(
                            RichText::new(line)
                                .monospace()
                                .size(11.5)
                                .color(theme.text_secondary),
                        );
                    }
                });
        });
    }
}

/// True when the text is a clean hex byte sequence (even digit count, hex
/// digits only; spaces/commas and a 0x prefix are allowed).
fn hex_text_ok(text: &str) -> bool {
    let cleaned = text.trim().replace([' ', ','], "");
    let digits = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
        .unwrap_or(&cleaned);
    digits.len().is_multiple_of(2) && digits.chars().all(|c| c.is_ascii_hexdigit())
}

fn num_warn(lang: Language) -> &'static str {
    bi(
        lang,
        "Invalid value - the default will be used when sending. Enter decimal or 0x-prefixed hex.",
        "输入无效——发送时将使用默认值。支持十进制或 0x 前缀十六进制。",
    )
}

fn hex_warn(lang: Language) -> &'static str {
    bi(
        lang,
        "Invalid hex - malformed bytes are dropped when sending. Use pairs of hex digits.",
        "十六进制无效——发送时畸形字节会被丢弃。请使用成对的十六进制数字。",
    )
}

/// Single-line input that flags unparseable text in red with a hover
/// explanation instead of failing silently at send time.
fn flagged_edit(
    ui: &mut Ui,
    text: &mut String,
    width: f32,
    ok: bool,
    hint: &str,
    warn: &str,
    theme: &crate::views::ui_kit::AppTheme,
) {
    let mut edit = egui::TextEdit::singleline(text).desired_width(width);
    if !hint.is_empty() {
        edit = edit.hint_text(hint);
    }
    if !ok {
        edit = edit.text_color(theme.data_negative);
    }
    let response = ui.add(edit);
    if !ok {
        response.on_hover_text(warn);
    }
}

/// Inline bilingual text helper for compact controls.
fn bi(lang: Language, en: &'static str, zh: &'static str) -> &'static str {
    match lang {
        Language::Chinese => zh,
        _ => en,
    }
}

fn send_canopen_frame(state: &mut AppState, tag: &str, cob_id: u16, data: &[u8]) {
    let lang = state.lang();
    let is_can = matches!(
        state.conn.active_conn,
        ConnectionType::Can | ConnectionType::CanFd
    );

    if is_can {
        let frame = crate::services::can_service::CanFrame {
            id: u32::from(cob_id),
            extended: cob_id > 0x7FF,
            fd: state.conn.active_conn == ConnectionType::CanFd,
            data: data.to_vec(),
            ..Default::default()
        };
        state.conn.can.send_frame(frame);
        let line = format!("[TX {}] ID={:#05X} {}", tag, cob_id, bytes_to_hex(data));
        state.protocol.canopen_log.push(line.clone());
        state.status_message = format!(
            "{} {} {}",
            bi(
                lang,
                "Simulated CANopen frame recorded",
                "CANopen 仿真帧已记录"
            ),
            data.len(),
            bi(lang, "bytes", "字节"),
        );
        state.add_info_log(&line);
        return;
    }

    match state.send_data(data) {
        Ok(()) => {
            let line = format!("[TX {}] ID={:#05X} {}", tag, cob_id, bytes_to_hex(data));
            state.protocol.canopen_log.push(line.clone());
            state.status_message = format!(
                "{} {} {}",
                bi(lang, "CANopen sent", "CANopen 已发送"),
                data.len(),
                bi(lang, "bytes", "字节"),
            );
            state.add_info_log(&line);
        }
        Err(e) => {
            state.status_message = format!(
                "{}: {}",
                bi(lang, "CANopen send error", "CANopen 发送失败"),
                e
            );
            state
                .protocol
                .canopen_log
                .push(format!("[ERR {}] {}", tag, e));
        }
    }
}

fn draw_meter(ui: &mut Ui, name: &str, ratio: f32, text: String, high_good: bool) {
    let ratio = ratio.clamp(0.0, 1.0);
    let color = if high_good {
        if ratio > 0.75 {
            Color32::from_rgb(100, 220, 140)
        } else if ratio > 0.45 {
            Color32::from_rgb(255, 200, 100)
        } else {
            Color32::from_rgb(220, 120, 120)
        }
    } else if ratio < 0.35 {
        Color32::from_rgb(100, 220, 140)
    } else if ratio < 0.7 {
        Color32::from_rgb(255, 200, 100)
    } else {
        Color32::from_rgb(220, 120, 120)
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(name).strong());
        ui.add(
            egui::ProgressBar::new(ratio)
                .desired_width(260.0)
                .fill(color)
                .text(text),
        );
    });
}

fn draw_status_chip(ui: &mut Ui, text: &str, ok: bool) {
    let (bg, fg) = if ok {
        (
            Color32::from_rgb(22, 58, 36),
            Color32::from_rgb(120, 230, 160),
        )
    } else {
        (
            Color32::from_rgb(65, 38, 20),
            Color32::from_rgb(255, 196, 110),
        )
    };

    egui::Frame::NONE
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, fg.gamma_multiply(0.7)))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(fg).monospace().size(11.5));
        });
}

fn draw_id_map(ui: &mut Ui, node_id: u8, lang: Language, theme: &crate::views::ui_kit::AppTheme) {
    ui.label(
        RichText::new(Tr::canopen_cobid_map(lang))
            .strong()
            .size(12.0),
    );
    let rows = [
        ("NMT", 0x000u16),
        ("EMCY", 0x080u16 + node_id as u16),
        ("TPDO1", 0x180u16 + node_id as u16),
        ("RPDO1", 0x200u16 + node_id as u16),
        ("TSDO", 0x580u16 + node_id as u16),
        ("RSDO", 0x600u16 + node_id as u16),
        ("Heartbeat", 0x700u16 + node_id as u16),
    ];

    egui::Grid::new("canopen_id_map")
        .num_columns(3)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Role").strong());
            ui.label(RichText::new("COB-ID").strong());
            ui.label(RichText::new("11-bit").strong());
            ui.end_row();
            for (role, id) in rows {
                ui.label(role);
                ui.label(RichText::new(format!("0x{:03X}", id)).monospace());
                ui.label(
                    RichText::new(format!("{:011b}", id & 0x07FF))
                        .monospace()
                        .color(theme.status_info),
                );
                ui.end_row();
            }
        });
}

fn draw_sdo_bits(ui: &mut Ui, cmd: u8, lang: Language, theme: &crate::views::ui_kit::AppTheme) {
    ui.label(
        RichText::new(Tr::canopen_sdo_bitfield(lang))
            .strong()
            .size(12.0),
    );
    let bits = format!("{:08b}", cmd);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("0b{}", bits))
                .monospace()
                .size(12.5)
                .color(theme.accent_blue),
        );
        ui.separator();
        ui.label(format!("ccs/scs={}", cmd >> 5));
        ui.label(format!("n(bytes not used)={}", (cmd >> 2) & 0x03));
        ui.label(format!("e(expedited)={}", (cmd >> 1) & 0x01));
        ui.label(format!("s(size indicated)={}", cmd & 0x01));
    });
}

fn parse_u8_text(text: &str) -> Option<u8> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u8>().ok()
    }
}

fn parse_u16_text(text: &str) -> Option<u16> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u16>().ok()
    }
}

fn parse_u32_text(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u32>().ok()
    }
}

fn draw_pdo_badge(ui: &mut Ui, text: &str, ok: bool) {
    let (bg, fg, stroke) = if ok {
        (
            Color32::from_rgb(24, 60, 36),
            Color32::from_rgb(120, 230, 150),
            Color32::from_rgb(60, 140, 80),
        )
    } else {
        (
            Color32::from_rgb(65, 42, 20),
            Color32::from_rgb(255, 195, 110),
            Color32::from_rgb(180, 120, 40),
        )
    };

    egui::Frame::NONE
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, stroke))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(fg).strong().size(10.0));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_u8_decimal() {
        assert_eq!(parse_u8_text("255"), Some(255));
    }

    #[test]
    fn test_parse_u8_hex() {
        assert_eq!(parse_u8_text("0xFF"), Some(255));
    }

    #[test]
    fn test_parse_u8_invalid() {
        assert_eq!(parse_u8_text("abc"), None);
    }

    #[test]
    fn test_parse_u16_decimal() {
        assert_eq!(parse_u16_text("65535"), Some(65535));
    }

    #[test]
    fn test_parse_u16_hex() {
        assert_eq!(parse_u16_text("0xFFFF"), Some(65535));
    }

    #[test]
    fn test_parse_u32_hex() {
        assert_eq!(parse_u32_text("0xFFFFFFFF"), Some(0xFFFFFFFF));
    }
    #[test]
    fn parse_u8_zero() {
        assert_eq!(parse_u8_text("0"), Some(0));
    }

    #[test]
    fn parse_u8_hex_lowercase() {
        assert_eq!(parse_u8_text("0xff"), Some(255));
    }

    #[test]
    fn parse_u8_hex_uppercase_prefix() {
        assert_eq!(parse_u8_text("0XAB"), Some(0xAB));
    }

    #[test]
    fn parse_u8_empty_string() {
        assert_eq!(parse_u8_text(""), None);
    }

    #[test]
    fn parse_u8_whitespace() {
        assert_eq!(parse_u8_text("  42  "), Some(42));
    }

    #[test]
    fn parse_u8_overflow() {
        assert_eq!(parse_u8_text("256"), None);
    }

    #[test]
    fn parse_u8_negative() {
        assert_eq!(parse_u8_text("-1"), None);
    }

    #[test]
    fn parse_u8_hex_no_prefix() {
        // "FF" without 0x prefix should fail decimal parse
        assert_eq!(parse_u8_text("FF"), None);
    }
    #[test]
    fn parse_u16_zero() {
        assert_eq!(parse_u16_text("0"), Some(0));
    }

    #[test]
    fn parse_u16_hex_lowercase() {
        assert_eq!(parse_u16_text("0xffff"), Some(0xFFFF));
    }

    #[test]
    fn parse_u16_hex_uppercase_prefix() {
        assert_eq!(parse_u16_text("0X1234"), Some(0x1234));
    }

    #[test]
    fn parse_u16_empty() {
        assert_eq!(parse_u16_text(""), None);
    }

    #[test]
    fn parse_u16_whitespace() {
        assert_eq!(parse_u16_text("  1000  "), Some(1000));
    }

    #[test]
    fn parse_u16_overflow() {
        assert_eq!(parse_u16_text("65536"), None);
    }

    #[test]
    fn parse_u16_negative() {
        assert_eq!(parse_u16_text("-1"), None);
    }

    #[test]
    fn parse_u16_hex_medium() {
        assert_eq!(parse_u16_text("0x1018"), Some(0x1018));
    }
    #[test]
    fn parse_u32_zero() {
        assert_eq!(parse_u32_text("0"), Some(0));
    }

    #[test]
    fn parse_u32_hex_lowercase() {
        assert_eq!(parse_u32_text("0xffffffff"), Some(0xFFFFFFFF));
    }

    #[test]
    fn parse_u32_decimal() {
        assert_eq!(parse_u32_text("1000000"), Some(1000000));
    }

    #[test]
    fn parse_u32_empty() {
        assert_eq!(parse_u32_text(""), None);
    }

    #[test]
    fn parse_u32_whitespace() {
        assert_eq!(parse_u32_text("  12345  "), Some(12345));
    }

    #[test]
    fn parse_u32_overflow() {
        assert_eq!(parse_u32_text("4294967296"), None);
    }

    #[test]
    fn parse_u32_hex_medium() {
        assert_eq!(parse_u32_text("0x60400001"), Some(0x60400001));
    }
    #[test]
    fn parse_hex_decimal_equivalence() {
        assert_eq!(parse_u8_text("0x0A"), parse_u8_text("10"));
        assert_eq!(parse_u16_text("0x03E8"), parse_u16_text("1000"));
        assert_eq!(parse_u32_text("0x000F4240"), parse_u32_text("1000000"));
    }

    #[test]
    fn parse_all_types_zero() {
        assert_eq!(parse_u8_text("0"), Some(0));
        assert_eq!(parse_u16_text("0"), Some(0));
        assert_eq!(parse_u32_text("0"), Some(0));
    }

    #[test]
    fn parse_all_types_max() {
        assert_eq!(parse_u8_text("255"), Some(255));
        assert_eq!(parse_u16_text("65535"), Some(65535));
        assert_eq!(parse_u32_text("4294967295"), Some(4294967295));
    }
}
