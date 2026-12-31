use chrono::{DateTime, Local, LocalResult, NaiveDateTime, TimeZone, Utc};
use eframe::egui;

use crate::guide::render_guide;
use crate::i18n::Language;
use crate::theme::ACCENT_COLOR;
use crate::workflow::{LoopState, LoopStep};

/// 时间转换工具
///
/// 提供时间戳转换、时区转换、日期格式化等功能。
/// 支持 Unix 时间戳、ISO 8601、RFC 2822 等格式。
#[derive(Default)]
pub struct TimeConverterTool {
    pub(crate) timestamp_input: String,
    pub(crate) datetime_input: String,
    output: String,
    detail: String,
    executed: bool,
    verified: bool,
    exported: bool,
}

impl TimeConverterTool {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn load_input(&mut self, text: String) {
        let trimmed = text.trim().to_string();
        let unsigned = trimmed.strip_prefix('-').unwrap_or(&trimmed);
        let looks_like_timestamp =
            !trimmed.is_empty() && unsigned.chars().all(|ch| ch.is_ascii_digit());
        if looks_like_timestamp {
            self.timestamp_input = trimmed;
            self.datetime_input.clear();
        } else {
            self.datetime_input = trimmed;
            self.timestamp_input.clear();
        }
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
        ui.heading(lang.tr("时间戳转换", "Timestamp Converter"));
        ui.label(lang.tr(
            "用于日志对时与时区排障。",
            "For log time alignment and timezone troubleshooting.",
        ));
        render_guide(
            ui,
            lang,
            "时间戳转换",
            "Timestamp Converter",
            &[
                (
                    "输入 Unix 时间戳或时间字符串",
                    "Enter Unix timestamp or datetime",
                ),
                ("点击对应转换按钮", "Click corresponding conversion button"),
                (
                    "检查 UTC/Local 与秒毫秒输出",
                    "Verify UTC/local and sec/ms output",
                ),
                ("复制结果给日志平台", "Copy output to log platform"),
            ],
        );
        ui.separator();

        ui.label(lang.tr("Unix 时间戳（秒/毫秒）", "Unix Timestamp (sec/ms)"));
        ui.text_edit_singleline(&mut self.timestamp_input);
        if ui
            .add(
                egui::Button::new(lang.tr("时间戳 → 时间", "Timestamp → Datetime"))
                    .fill(ACCENT_COLOR),
            )
            .clicked()
        {
            self.timestamp_to_datetime(lang);
        }

        ui.separator();
        ui.label(lang.tr(
            "时间字符串（YYYY-MM-DD HH:MM:SS）",
            "Datetime String (YYYY-MM-DD HH:MM:SS)",
        ));
        ui.text_edit_singleline(&mut self.datetime_input);
        if ui
            .button(lang.tr("时间 → 时间戳", "Datetime → Timestamp"))
            .clicked()
        {
            self.datetime_to_timestamp(lang);
        }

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
            [ui.available_width(), 180.0],
            egui::TextEdit::multiline(&mut self.output)
                .hint_text(lang.tr("转换结果", "Conversion results")),
        );

        if ui.button(lang.tr("复制输出", "Copy Output")).clicked() {
            ctx.copy_text(self.output.clone());
            self.exported = !self.output.is_empty();
        }
    }

    pub fn loop_steps(&self, lang: Language) -> Vec<LoopStep> {
        let has_input =
            !self.timestamp_input.trim().is_empty() || !self.datetime_input.trim().is_empty();
        vec![
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "输入"
                } else {
                    "Input"
                },
                state: if has_input {
                    LoopState::Done
                } else {
                    LoopState::Pending
                },
                detail: if has_input {
                    lang.tr("已输入时间戳或时间字符串", "Input captured")
                } else {
                    lang.tr("等待输入转换源数据", "Waiting for source input")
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
                    lang.tr("执行后校验时间格式", "Validate format after run")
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
                    lang.tr("已完成时间转换", "Conversion done")
                } else {
                    lang.tr("点击任一转换按钮", "Click one conversion")
                },
            },
            LoopStep {
                name: if matches!(lang, Language::Zh) {
                    "验证"
                } else {
                    "Verify"
                },
                state: if self.verified {
                    LoopState::Done
                } else if self.executed {
                    LoopState::Warning
                } else {
                    LoopState::Pending
                },
                detail: if self.verified {
                    lang.tr("结果可用于日志比对", "Ready for log correlation")
                } else {
                    lang.tr("请检查输入格式", "Check input format")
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
                    lang.tr("已复制结果", "Copied")
                } else {
                    lang.tr("复制给日志平台/工单系统", "Copy to log/ticket system")
                },
            },
        ]
    }

    pub(crate) fn timestamp_to_datetime(&mut self, lang: Language) {
        self.executed = true;
        self.exported = false;

        let text = self.timestamp_input.trim();
        let parsed = text.parse::<i64>();
        let raw = match parsed {
            Ok(v) => v,
            Err(err) => {
                self.verified = false;
                self.output.clear();
                self.detail = format!(
                    "{}: {err}",
                    lang.tr("时间戳解析失败", "Timestamp parse failed")
                );
                return;
            }
        };

        let dt_utc = if text.len() >= 13 {
            DateTime::<Utc>::from_timestamp_millis(raw)
        } else {
            DateTime::<Utc>::from_timestamp(raw, 0)
        };

        match dt_utc {
            Some(value) => {
                let dt_local = value.with_timezone(&Local);
                self.output = format!(
                    "UTC:   {}\nLocal: {}",
                    value.format("%Y-%m-%d %H:%M:%S"),
                    dt_local.format("%Y-%m-%d %H:%M:%S")
                );
                self.verified = true;
                self.detail = lang.tr("时间戳转换成功", "Timestamp converted");
            }
            None => {
                self.output.clear();
                self.verified = false;
                self.detail = lang.tr("时间戳超出可转换范围", "Out of range");
            }
        }
    }

    pub(crate) fn datetime_to_timestamp(&mut self, lang: Language) {
        self.executed = true;
        self.exported = false;

        let text = self.datetime_input.trim();
        match NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S") {
            Ok(naive) => match Local.from_local_datetime(&naive) {
                LocalResult::Single(dt) => {
                    self.output = format!(
                        "seconds: {}\nmillis:  {}",
                        dt.timestamp(),
                        dt.timestamp_millis()
                    );
                    self.verified = true;
                    self.detail = lang.tr("时间字符串转换成功", "Datetime converted");
                }
                _ => {
                    self.output.clear();
                    self.verified = false;
                    self.detail = lang.tr(
                        "本地时区时间无效或存在歧义",
                        "Invalid or ambiguous local time",
                    );
                }
            },
            Err(err) => {
                self.output.clear();
                self.verified = false;
                self.detail = format!(
                    "{}: {err}",
                    lang.tr("时间格式错误", "Datetime format error")
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    fn tool() -> TimeConverterTool {
        TimeConverterTool::default()
    }

    #[test]
    fn test_timestamp_to_datetime_seconds() {
        let mut t = tool();
        t.timestamp_input = "1704067200".into();
        t.timestamp_to_datetime(Language::En);
        assert!(t.verified);
        assert!(t.output.contains("2024-01-01"));
    }

    #[test]
    fn test_timestamp_to_datetime_millis() {
        let mut t = tool();
        t.timestamp_input = "1704067200000".into();
        t.timestamp_to_datetime(Language::En);
        assert!(t.verified);
    }

    #[test]
    fn test_timestamp_to_datetime_zero() {
        let mut t = tool();
        t.timestamp_input = "0".into();
        t.timestamp_to_datetime(Language::En);
        assert!(t.verified);
        assert!(t.output.contains("1970"));
    }

    #[test]
    fn test_timestamp_to_datetime_invalid() {
        let mut t = tool();
        t.timestamp_input = "abc".into();
        t.timestamp_to_datetime(Language::En);
        assert!(!t.verified);
    }

    #[test]
    fn test_datetime_to_timestamp_valid() {
        let mut t = tool();
        t.datetime_input = "2024-01-01 00:00:00".into();
        t.datetime_to_timestamp(Language::En);
        assert!(t.verified);
        assert!(t.output.contains("seconds:"));
        assert!(t.output.contains("millis:"));
    }

    #[test]
    fn test_datetime_to_timestamp_invalid_format() {
        let mut t = tool();
        t.datetime_input = "not-a-date".into();
        t.datetime_to_timestamp(Language::En);
        assert!(!t.verified);
    }

    #[test]
    fn test_load_input_detects_timestamp() {
        let mut t = tool();
        t.load_input("1704067200".into());
        assert_ne!(t.timestamp_input, "");
        assert_eq!(t.datetime_input, "");
    }

    #[test]
    fn test_load_input_detects_datetime() {
        let mut t = tool();
        t.load_input("2024-01-01 00:00:00".into());
        assert_ne!(t.datetime_input, "");
        assert_eq!(t.timestamp_input, "");
    }

    #[test]
    fn test_load_input_detects_negative_timestamp_and_empty() {
        let mut t = tool();
        t.load_input("-1704067200".into());
        assert_eq!(t.timestamp_input, "-1704067200");
        assert_eq!(t.datetime_input, "");
        t.load_input("   ".into());
        assert!(t.timestamp_input.is_empty());
        assert!(t.datetime_input.is_empty());
    }

    #[test]
    fn test_negative_timestamp() {
        let mut t = tool();
        t.timestamp_input = "-1".into();
        t.timestamp_to_datetime(Language::En);
        assert!(t.verified);
    }

    #[test]
    fn test_output_text_empty() {
        let t = tool();
        assert!(t.output_text().is_none());
    }

    #[test]
    fn test_output_text_some() {
        let mut t = tool();
        t.output = "test".into();
        assert_eq!(t.output_text(), Some("test"));
    }

    #[test]
    fn test_clear() {
        let mut t = tool();
        t.output = "test".into();
        t.executed = true;
        t.clear();
        assert_eq!(t.output, "");
        assert!(!t.executed);
    }
}
