use crate::app::{AppState, LogDirection};
use crate::i18n::{Language, Tr};
use crate::views::ui_kit::{page_header, section_title, settings_card};
use egui::{Color32, RichText, Ui};
use robot_control_core::error::AppResult;
use std::path::PathBuf;

fn tr_filters(lang: Language) -> &'static str {
    match lang {
        Language::English => "Filters",
        Language::Chinese => "筛选条件",
    }
}

fn tr_search(lang: Language) -> &'static str {
    match lang {
        Language::English => "Search",
        Language::Chinese => "搜索",
    }
}

fn tr_search_hint(lang: Language) -> &'static str {
    match lang {
        Language::English => "Keyword: channel/data/timestamp",
        Language::Chinese => "关键词: 通道/数据/时间",
    }
}

fn tr_results(lang: Language) -> &'static str {
    match lang {
        Language::English => "Analysis Results",
        Language::Chinese => "分析结果",
    }
}

fn tr_no_results(lang: Language) -> &'static str {
    match lang {
        Language::English => Tr::no_matching_logs(lang),
        Language::Chinese => "未匹配到日志。",
    }
}

fn tr_export_success(path: &std::path::Path, lang: Language) -> String {
    match lang {
        Language::English => format!("Analysis exported: {}", path.display()),
        Language::Chinese => format!("分析结果已导出: {}", path.display()),
    }
}

fn tr_export_failed(err: &str, lang: Language) -> String {
    match lang {
        Language::English => format!("Export failed: {}", err),
        Language::Chinese => format!("导出失败: {}", err),
    }
}

fn direction_label(direction: LogDirection) -> &'static str {
    match direction {
        LogDirection::Tx => "TX",
        LogDirection::Rx => "RX",
        LogDirection::Info => "INFO",
    }
}

fn direction_color(direction: LogDirection, theme: &crate::views::ui_kit::AppTheme) -> Color32 {
    match direction {
        LogDirection::Tx => theme.tx_color,
        LogDirection::Rx => theme.rx_color,
        LogDirection::Info => theme.info_color,
    }
}

fn include_direction(state: &AppState, direction: LogDirection) -> bool {
    match direction {
        LogDirection::Tx => state.ui.analysis_filter_tx,
        LogDirection::Rx => state.ui.analysis_filter_rx,
        LogDirection::Info => state.ui.analysis_filter_info,
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    page_header(ui, Tr::tab_protocol_analysis(lang), "packet");

    settings_card(ui, |ui| {
        section_title(ui, tr_filters(lang));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut state.ui.analysis_filter_tx, "TX");
            ui.checkbox(&mut state.ui.analysis_filter_rx, "RX");
            ui.checkbox(&mut state.ui.analysis_filter_info, "INFO");
        });

        ui.add_space(6.0);
        ui.label(tr_search(lang));
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut state.ui.analysis_query)
                .on_hover_text(tr_search_hint(lang));
            if !state.ui.analysis_query.is_empty()
                && ui
                    .small_button(if lang == Language::Chinese {
                        "清除"
                    } else {
                        "Clear"
                    })
                    .clicked()
            {
                state.ui.analysis_query.clear();
            }
        });

        ui.add_space(8.0);
        if ui.button(Tr::menu_export_log(lang)).clicked() {
            match export_analysis_csv(state) {
                Ok(path) => state.status_message = tr_export_success(&path, lang),
                Err(e) => state.status_message = tr_export_failed(&e.to_string(), lang),
            }
        }
    });

    ui.add_space(10.0);
    settings_card(ui, |ui| {
        section_title(ui, tr_results(lang));

        let query = state.ui.analysis_query.trim().to_lowercase();
        let filtered: Vec<_> = state
            .log
            .log_entries
            .iter()
            .rev()
            .filter(|entry| include_direction(state, entry.direction))
            .filter(|entry| {
                if query.is_empty() {
                    return true;
                }
                entry.timestamp.to_lowercase().contains(&query)
                    || entry.channel.to_lowercase().contains(&query)
                    || direction_label(entry.direction)
                        .to_lowercase()
                        .contains(&query)
                    || entry.format_data().to_lowercase().contains(&query)
            })
            .take(500)
            .collect();

        if filtered.is_empty() {
            crate::views::ui_kit::empty_state(
                ui,
                "packet",
                "No Matching Logs",
                tr_no_results(lang),
                &theme,
            );
            return;
        }

        const ROW_HEIGHT: f32 = 20.0;
        egui::ScrollArea::vertical()
            .max_height(420.0)
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, filtered.len(), |ui, row_range| {
                for index in row_range {
                    let entry = filtered[index];
                    let dir_label = direction_label(entry.direction);
                    let dir_color = direction_color(entry.direction, &theme);
                    let bg_chip = dir_color.gamma_multiply(0.18);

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
                            .stroke(egui::Stroke::new(1.0_f32, dir_color.gamma_multiply(0.6)))
                            .corner_radius(3.0)
                            .inner_margin(egui::Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(dir_label)
                                        .size(10.5)
                                        .color(dir_color)
                                        .strong()
                                        .monospace(),
                                );
                            });
                        ui.add(
                            egui::Label::new(
                                RichText::new(entry.format_data())
                                    .size(12.0)
                                    .color(theme.text_primary)
                                    .monospace(),
                            )
                            .truncate(),
                        );
                    });
                }
            });
    });
}

fn csv_escape(value: &str) -> String {
    let mut escaped = value.replace('"', "\"\"");
    if matches!(
        escaped.as_bytes().first(),
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r')
    ) {
        escaped.insert(0, '\'');
    }
    format!("\"{escaped}\"")
}

pub fn export_analysis_csv(state: &AppState) -> AppResult<PathBuf> {
    let mut export_dir = AppState::user_prefs_path();
    export_dir.pop();
    export_dir.push("exports");
    std::fs::create_dir_all(&export_dir).map_err(|e| format!("create export dir failed: {}", e))?;

    let file_name = format!(
        "protocol_analysis_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    let file_path = export_dir.join(file_name);

    let mut csv = String::from("timestamp,channel,direction,display_mode,data\n");
    for entry in &state.log.log_entries {
        let direction = direction_label(entry.direction);
        let mode = match entry.display_mode {
            crate::app::DisplayMode::Hex => "HEX",
            crate::app::DisplayMode::Ascii => "ASCII",
            crate::app::DisplayMode::Mixed => "MIXED",
        };
        csv.push_str(&format!(
            "{},{},{},{},{}\n",
            csv_escape(&entry.timestamp),
            csv_escape(&entry.channel),
            csv_escape(direction),
            csv_escape(mode),
            csv_escape(&entry.format_data())
        ));
    }

    std::fs::write(&file_path, csv).map_err(|e| format!("write export file failed: {}", e))?;
    Ok(file_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::LogDirection;

    #[test]
    fn test_csv_escape_simple() {
        assert_eq!(csv_escape("hello"), "\"hello\"");
    }

    #[test]
    fn test_csv_escape_with_comma() {
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
    }

    #[test]
    fn test_csv_escape_with_quotes() {
        assert_eq!(csv_escape("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn test_direction_label() {
        assert_eq!(direction_label(LogDirection::Tx), "TX");
        assert_eq!(direction_label(LogDirection::Rx), "RX");
        assert_eq!(direction_label(LogDirection::Info), "INFO");
    }
}
