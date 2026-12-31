use eframe::egui;

use crate::guide::render_guide;
use crate::i18n::Language;
use crate::theme::ACCENT_COLOR;
use crate::workflow::{LoopState, LoopStep};

/// CSV 清洗工具
///
/// 提供去重、筛选、格式转换等功能。
/// 支持自定义分隔符和编码格式。
#[derive(Default)]
pub struct CsvCleanerTool {
    pub(crate) input: String,
    output: String,
    pub(crate) dedup: bool,
    detail: String,
    executed: bool,
    verified: bool,
    exported: bool,
}

impl CsvCleanerTool {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn load_input(&mut self, text: String) {
        self.input = text;
        self.output.clear();
        self.detail.clear();
        self.executed = false;
        self.verified = false;
        self.exported = false;
    }

    pub fn output_text(&self) -> Option<&str> {
        if self.output.trim().is_empty() {
            None
        } else {
            Some(&self.output)
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, lang: Language) {
        let wide = ui.available_width() >= 920.0;
        let editor_height = if wide { 220.0 } else { 190.0 };

        ui.heading(lang.tr("CSV 清洗工坊", "CSV Cleaner"));
        ui.label(lang.tr(
            "用于 CSV 列宽一致性检查、去重与快速清洗。",
            "Clean CSV rows with consistency checks and deduplication.",
        ));
        render_guide(
            ui,
            lang,
            "CSV 清洗工坊",
            "CSV Cleaner",
            &[
                ("粘贴原始 CSV", "Paste raw CSV"),
                ("按需启用去重", "Enable deduplication if needed"),
                ("执行清洗并检查结果", "Run cleanup and inspect result"),
                ("复制输出到下游系统", "Copy output to downstream systems"),
            ],
        );
        ui.separator();

        ui.label(lang.tr("输入 CSV", "Input CSV"));
        ui.add_sized(
            [ui.available_width(), editor_height],
            egui::TextEdit::multiline(&mut self.input).hint_text("col_a,col_b,..."),
        );

        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.dedup, lang.tr("去重相同行", "Deduplicate rows"));
            if ui
                .add(egui::Button::new(lang.tr("执行清洗", "Run cleaning")).fill(ACCENT_COLOR))
                .clicked()
            {
                self.execute(lang);
            }
        });

        if !self.detail.is_empty() {
            let color = if self.verified {
                egui::Color32::LIGHT_GREEN
            } else {
                egui::Color32::LIGHT_RED
            };
            ui.colored_label(color, &self.detail);
        }

        ui.separator();
        ui.label(lang.tr("输出", "Output"));
        ui.add_sized(
            [ui.available_width(), editor_height],
            egui::TextEdit::multiline(&mut self.output),
        );
        if ui.button(lang.tr("复制输出", "Copy output")).clicked() {
            ctx.copy_text(self.output.clone());
            self.exported = !self.output.trim().is_empty();
        }
    }

    pub fn loop_steps(&self, lang: Language) -> Vec<LoopStep> {
        let input_ok = !self.input.trim().is_empty();
        vec![
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "输入"
                } else {
                    "Input"
                },
                state: if input_ok {
                    LoopState::Done
                } else {
                    LoopState::Pending
                },
                detail: if input_ok {
                    match lang {
                        Language::Zh => format!("{} 行输入", self.input.lines().count()),
                        Language::En => format!("{} input rows", self.input.lines().count()),
                    }
                } else {
                    lang.tr("等待输入 CSV", "Waiting for CSV input")
                },
            },
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "校验"
                } else {
                    "Validate"
                },
                state: if self.verified {
                    LoopState::Done
                } else if self.executed {
                    LoopState::Warning
                } else {
                    LoopState::Pending
                },
                detail: if self.detail.is_empty() {
                    lang.tr("待执行后生成一致性结果", "Consistency result after run")
                } else {
                    self.detail.clone()
                },
            },
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "执行"
                } else {
                    "Execute"
                },
                state: if self.executed {
                    LoopState::Done
                } else {
                    LoopState::Pending
                },
                detail: if self.executed {
                    lang.tr("已完成清洗", "Cleanup finished")
                } else {
                    lang.tr("点击执行清洗", "Click run cleaning")
                },
            },
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "验证"
                } else {
                    "Verify"
                },
                state: if self.executed && self.verified {
                    LoopState::Done
                } else if self.executed {
                    LoopState::Warning
                } else {
                    LoopState::Pending
                },
                detail: if self.executed {
                    lang.tr("可直接用于导入或下游处理", "Ready for import/downstream")
                } else {
                    lang.tr("执行后可验证结果", "Run to verify result")
                },
            },
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "导出"
                } else {
                    "Export"
                },
                state: if self.exported {
                    LoopState::Done
                } else {
                    LoopState::Pending
                },
                detail: if self.exported {
                    lang.tr("已复制输出", "Copied")
                } else {
                    lang.tr("复制结果给下游系统", "Copy output to downstream")
                },
            },
        ]
    }

    pub(crate) fn execute(&mut self, lang: Language) {
        self.executed = true;
        self.exported = false;

        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut parse_error = None;
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(self.input.as_bytes());
        for record in reader.records() {
            match record {
                Ok(record) => rows.push(
                    record
                        .iter()
                        .map(|field| field.trim().to_string())
                        .collect(),
                ),
                Err(error) => {
                    parse_error = Some(error.to_string());
                    break;
                }
            }
        }

        let invalid = rows.first().map_or(0, |header| {
            rows.iter()
                .skip(1)
                .filter(|row| row.len() != header.len())
                .count()
        });

        let mut output_rows = Vec::new();
        if !rows.is_empty() {
            // Keep the header in its original position; only data rows are
            // eligible for deduplication.
            output_rows.push(rows[0].clone());
            let mut data_rows = rows.into_iter().skip(1).collect::<Vec<_>>();
            if self.dedup {
                let mut seen = std::collections::HashSet::new();
                data_rows.retain(|row| seen.insert(row.clone()));
            }
            output_rows.extend(data_rows);
        }

        let mut writer = csv::WriterBuilder::new()
            .has_headers(false)
            .from_writer(Vec::new());
        for row in &output_rows {
            let _ = writer.write_record(row);
        }
        let bytes = writer.into_inner().unwrap_or_default();
        self.output = String::from_utf8_lossy(&bytes).trim_end().to_string();

        self.verified = parse_error.is_none() && invalid == 0;
        self.detail = if let Some(error) = parse_error {
            match lang {
                Language::Zh => format!("CSV 解析失败：{error}"),
                Language::En => format!("CSV parse failed: {error}"),
            }
        } else if self.verified {
            match lang {
                Language::Zh => format!("清洗完成：{} 行，列宽一致", output_rows.len()),
                Language::En => {
                    format!("Cleaned {} rows with consistent columns", output_rows.len())
                }
            }
        } else {
            match lang {
                Language::Zh => format!(
                    "清洗完成：{} 行，{} 行列宽不一致",
                    output_rows.len(),
                    invalid
                ),
                Language::En => format!(
                    "Cleaned {} rows, {} rows have inconsistent columns",
                    output_rows.len(),
                    invalid
                ),
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    #[test]
    fn test_csv_cleaner_deduplicates_and_reports_consistency() {
        let mut tool = CsvCleanerTool {
            input: "id,name\n1,Alice\n1,Alice\n2,Bob\n".to_string(),
            dedup: true,
            ..Default::default()
        };

        tool.execute(Language::En);
        assert!(tool.verified);
        assert_eq!(tool.output.lines().count(), 3);
        assert_eq!(tool.output.lines().next(), Some("id,name"));
    }

    #[test]
    fn test_csv_cleaner_preserves_header_and_quoted_commas() {
        let mut tool = CsvCleanerTool {
            input: "id,name\n1,\"Alice,Smith\"\n1,\"Alice,Smith\"\n2,Bob\n".to_string(),
            dedup: true,
            ..Default::default()
        };

        tool.execute(Language::En);
        assert!(tool.verified);
        assert_eq!(tool.output.lines().next(), Some("id,name"));
        assert!(tool.output.contains("\"Alice,Smith\""));
        assert_eq!(tool.output.lines().count(), 3);
    }

    #[test]
    fn test_csv_cleaner_marks_inconsistent_rows() {
        let mut tool = CsvCleanerTool {
            input: "id,name\n1,Alice\n2\n".to_string(),
            ..Default::default()
        };

        tool.execute(Language::Zh);
        assert!(!tool.verified);
        assert!(tool.detail.contains("列宽不一致"));
    }
}
