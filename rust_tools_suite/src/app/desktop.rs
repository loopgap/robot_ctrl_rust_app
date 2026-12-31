//! Native workbench for quick transforms. The full editor owns advanced forms and hardware.
use super::{ActiveTool, Language, ToolSuiteApp, UuidBatchTool, UI_SCALE_STEP_PERCENT};
use crate::tools::checksum::ChecksumAlgo;
use crate::workflow::LoopState;
use desktop_ui::{button, Palette};
use gpui::{
    div, prelude::*, rems, ClipboardItem, Context, Div, FocusHandle, FontWeight, KeyDownEvent,
    ScrollHandle, Stateful, Window,
};
use std::sync::mpsc::Sender;

pub(crate) fn run(app: ToolSuiteApp) -> Option<ToolSuiteApp> {
    desktop_ui::run::<ToolSuiteApp, Workbench>(
        "Rust Tools Suite",
        app,
        |app, handoff, window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            Workbench {
                app: Some(app),
                handoff,
                focus,
                navigation: ScrollHandle::new(),
                content: ScrollHandle::new(),
                menu_open: false,
                warning: None,
            }
        },
    )
}

struct Workbench {
    app: Option<ToolSuiteApp>,
    handoff: Sender<ToolSuiteApp>,
    focus: FocusHandle,
    navigation: ScrollHandle,
    content: ScrollHandle,
    menu_open: bool,
    warning: Option<String>,
}

type Transform = fn(&mut ToolSuiteApp, Language);

#[derive(Clone, Copy)]
enum Command {
    Select(ActiveTool),
    Menu,
    ToggleLanguage,
    ToggleTheme,
    Zoom(i32),
    Paste,
    PastePattern,
    Sample,
    Open,
    Clear,
    Run(Transform),
    Copy,
    Save,
    Editor,
}

impl ActiveTool {
    fn operations(self, lang: Language) -> Vec<(String, Transform)> {
        match self {
            Self::Checksum => vec![
                (ChecksumAlgo::Crc32.label().into(), |app, lang| {
                    app.checksum.algo = ChecksumAlgo::Crc32;
                    app.checksum.execute(lang);
                }),
                (ChecksumAlgo::Fnv1a64.label().into(), |app, lang| {
                    app.checksum.algo = ChecksumAlgo::Fnv1a64;
                    app.checksum.execute(lang);
                }),
                (ChecksumAlgo::Sha256.label().into(), |app, lang| {
                    app.checksum.algo = ChecksumAlgo::Sha256;
                    app.checksum.execute(lang);
                }),
            ],
            Self::Json => vec![
                (lang.tr("格式化", "Format"), |app, lang| {
                    app.json.format_pretty(lang)
                }),
                (lang.tr("压缩", "Compact"), |app, lang| {
                    app.json.compact(lang)
                }),
            ],
            Self::Base64 => vec![
                (lang.tr("编码", "Encode"), |app, lang| {
                    app.base64_tool.encode(lang)
                }),
                (lang.tr("解码", "Decode"), |app, lang| {
                    app.base64_tool.decode(lang)
                }),
            ],
            Self::UrlCodec => vec![
                (lang.tr("编码", "Encode"), |app, lang| {
                    app.url_codec.encode(lang)
                }),
                (lang.tr("解码", "Decode"), |app, lang| {
                    app.url_codec.decode(lang)
                }),
            ],
            Self::CsvCleaner => vec![
                (lang.tr("清洗", "Clean"), |app, lang| {
                    app.csv_cleaner.dedup = false;
                    app.csv_cleaner.execute(lang);
                }),
                (
                    lang.tr("清洗并去重", "Clean and deduplicate"),
                    |app, lang| {
                        app.csv_cleaner.dedup = true;
                        app.csv_cleaner.execute(lang);
                    },
                ),
            ],
            Self::TimeConverter => vec![(lang.tr("转换时间", "Convert time"), |app, lang| {
                if app.time_converter.timestamp_input.is_empty() {
                    app.time_converter.datetime_to_timestamp(lang);
                } else {
                    app.time_converter.timestamp_to_datetime(lang);
                }
            })],
            Self::Log => vec![(lang.tr("筛选日志", "Filter log"), |app, lang| {
                app.log.execute(lang)
            })],
            Self::RegexWorkbench => vec![(lang.tr("匹配行", "Match lines"), |app, lang| {
                app.regex_workbench.run(lang)
            })],
            Self::UuidBatch => vec![(lang.tr("生成 UUID", "Generate UUIDs"), |app, lang| {
                app.uuid_batch.generate(lang)
            })],
            Self::At32BootEntry => vec![],
            #[cfg(feature = "jwt")]
            Self::JwtInspector => vec![],
        }
    }
}

impl ToolSuiteApp {
    fn input_preview(&self) -> &str {
        match self.active {
            ActiveTool::Checksum => &self.checksum.input,
            ActiveTool::Json => &self.json.input,
            ActiveTool::UrlCodec => &self.url_codec.input,
            ActiveTool::Base64 => &self.base64_tool.input,
            ActiveTool::CsvCleaner => &self.csv_cleaner.input,
            ActiveTool::Log => &self.log.input,
            ActiveTool::RegexWorkbench => &self.regex_workbench.input,
            ActiveTool::TimeConverter if self.time_converter.timestamp_input.is_empty() => {
                &self.time_converter.datetime_input
            }
            ActiveTool::TimeConverter => &self.time_converter.timestamp_input,
            ActiveTool::UuidBatch => &self.uuid_batch.count,
            ActiveTool::At32BootEntry => "",
            #[cfg(feature = "jwt")]
            ActiveTool::JwtInspector => "",
        }
    }

    fn pattern(&self) -> Option<&str> {
        match self.active {
            ActiveTool::Log => Some(&self.log.include_regex),
            ActiveTool::RegexWorkbench => Some(&self.regex_workbench.pattern),
            _ => None,
        }
    }

    fn set_pattern(&mut self, pattern: String) {
        let text = match self.active {
            ActiveTool::Log => {
                self.log.include_regex = pattern;
                std::mem::take(&mut self.log.input)
            }
            ActiveTool::RegexWorkbench => {
                self.regex_workbench.pattern = pattern;
                std::mem::take(&mut self.regex_workbench.input)
            }
            _ => return,
        };
        self.load_input_for_active(text);
    }
}

fn paste_uuid_count(tool: &mut UuidBatchTool, text: &str) -> bool {
    let Ok(count @ 1..=1000) = text.trim().parse::<usize>() else {
        return false;
    };
    tool.clear();
    tool.count = count.to_string();
    true
}

impl Workbench {
    fn invoke(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app.as_mut() else { return };
        let lang = app.language;
        match command {
            Command::Select(tool) => {
                app.set_active_tool(tool);
                self.content.set_offset(gpui::Point::default());
                if let Some(index) = ActiveTool::all().position(|item| item == tool) {
                    self.navigation.scroll_to_item(index);
                }
                self.menu_open = false;
                self.focus.focus(window, cx);
                app.status_message.clear();
            }
            Command::Menu => {
                self.menu_open = !self.menu_open;
                if self.menu_open {
                    self.navigation.scroll_to_item(0);
                }
                self.focus.focus(window, cx);
            }
            Command::ToggleLanguage => {
                app.language = lang.toggle();
                app.status_message.clear();
            }
            Command::ToggleTheme => app.dark_mode = !app.dark_mode,
            Command::Zoom(step) => app.step_ui_scale(step),
            Command::Open => app.open_input_file_for_active(),
            Command::Save => app.save_output_file_for_active(),
            Command::Sample => {
                app.load_sample_for_active();
                if app.pattern().is_some_and(str::is_empty) {
                    app.set_pattern("ERROR".into());
                }
            }
            Command::Paste | Command::PastePattern => {
                if let Some(text) = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .filter(|text| !text.is_empty())
                {
                    if matches!(command, Command::PastePattern) {
                        app.set_pattern(text);
                    } else if app.active == ActiveTool::UuidBatch {
                        if !paste_uuid_count(&mut app.uuid_batch, &text) {
                            app.set_status(lang.tr(
                                "请粘贴 1 至 1000 的整数",
                                "Paste a whole number from 1 to 1000",
                            ));
                            cx.notify();
                            return;
                        }
                    } else {
                        app.load_input_for_active(text);
                    }
                    app.set_status(lang.tr("已粘贴", "Pasted"));
                } else {
                    app.set_status(lang.tr("剪贴板中没有文本", "Clipboard contains no text"));
                }
            }
            Command::Clear => {
                app.clear_active_tool();
                app.set_status(lang.tr("已清空当前工具", "Cleared current tool"));
            }
            Command::Run(transform) => {
                if app.input_preview().is_empty() {
                    app.set_status(lang.tr(
                        "请先粘贴、导入或加载示例",
                        "Paste, open a file or load a sample first",
                    ));
                } else if app.active == ActiveTool::RegexWorkbench
                    && app.regex_workbench.pattern.trim().is_empty()
                {
                    app.set_status(
                        lang.tr("请先粘贴正则表达式", "Paste a regular expression first"),
                    );
                } else {
                    transform(app, lang);
                    if app.active_output_text().is_some() {
                        app.status_message.clear();
                    } else {
                        app.set_status(lang.tr("没有输出内容", "No output produced"));
                    }
                }
            }
            Command::Copy => {
                if let Some(text) = app.active_output_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.into_owned()));
                    app.set_status(lang.tr("结果已复制", "Result copied"));
                } else {
                    app.set_status(lang.tr("暂无可复制的结果", "No result to copy"));
                }
            }
            Command::Editor => {
                if let Some(app) = self.app.take() {
                    if let Err(error) = self.handoff.send(app) {
                        self.app = Some(error.0);
                        self.warning =
                            Some(lang.tr("无法打开完整编辑器", "Could not open full editor"));
                        cx.notify();
                    } else {
                        window.remove_window();
                    }
                }
                return;
            }
        }
        if matches!(
            command,
            Command::Select(_) | Command::Run(_) | Command::Open
        ) {
            self.warning = app
                .active_steps()
                .into_iter()
                .find(|step| matches!(step.state, LoopState::Warning))
                .map(|step| step.detail);
        } else if matches!(
            command,
            Command::Clear | Command::Sample | Command::Paste | Command::PastePattern
        ) {
            self.warning = None;
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app.as_ref() else { return };
        let key = &event.keystroke;
        if self.menu_open && key.key == "escape" && !key.modifiers.modified() {
            cx.stop_propagation();
            self.invoke(Command::Menu, window, cx);
            return;
        }
        if event.is_held || !key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let operations = app.active.operations(app.language);
        let input = !operations.is_empty() && app.active_tool_supports_input_file();
        let command = match (key.key.as_str(), key.modifiers.shift) {
            ("tab", shift) => Command::Select(app.active.adjacent(!shift)),
            ("l", true) => Command::ToggleLanguage,
            ("=", _) | ("+", _) => Command::Zoom(UI_SCALE_STEP_PERCENT),
            ("-", false) => Command::Zoom(-UI_SCALE_STEP_PERCENT),
            ("o", false) if input => Command::Open,
            ("v", false) if !operations.is_empty() => Command::Paste,
            ("k", false) if !operations.is_empty() => Command::Clear,
            ("s", true) if !operations.is_empty() => Command::Save,
            ("c", false) if !operations.is_empty() => Command::Copy,
            ("enter", false) if !operations.is_empty() => Command::Run(operations[0].1),
            _ => return,
        };
        cx.stop_propagation();
        self.invoke(command, window, cx);
    }
}

fn preview(text: &str) -> String {
    const LIMIT: usize = 4096;
    if let Some((end, _)) = text.char_indices().nth(LIMIT) {
        format!("{}…", &text[..end])
    } else {
        text.into()
    }
}

fn row() -> Div {
    div().flex().items_center().flex_wrap().gap_2()
}

fn pane(
    id: &'static str,
    title: String,
    text: &str,
    placeholder: String,
    actions: Div,
    p: Palette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .min_h(rems(14.))
        .flex_1()
        .bg(p.panel)
        .border_1()
        .border_color(p.line)
        .rounded_lg()
        .child(
            row()
                .justify_between()
                .p_3()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .when(!text.is_empty(), |bar| {
                    bar.child(
                        div()
                            .text_sm()
                            .text_color(p.muted)
                            .child(format!("{} B", text.len())),
                    )
                }),
        )
        .child(
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_scroll()
                .bg(p.bg)
                .mx_3()
                .p_3()
                .rounded_md()
                .when(text.is_empty(), |body| {
                    body.text_color(p.muted).child(placeholder)
                })
                .when(!text.is_empty(), |body| {
                    body.font_family("Consolas").child(preview(text))
                }),
        )
        .child(actions.p_3().flex_shrink_0())
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(app) = &self.app else {
            return div().into_any_element();
        };
        let lang = app.language;
        let p = Palette::new(app.dark_mode, false);
        let rem = desktop_ui::rem_size(app.ui_scale_percent);
        window.set_rem_size(rem);
        let narrow = window.viewport_size().width < rem * 47.;
        let stack = window.viewport_size().width < rem * 64.;
        let operations = app.active.operations(lang);
        let control = |id: &'static str, label: String, command| -> Stateful<Div> {
            button(id, label, p)
                .on_click(cx.listener(move |this, _, window, cx| this.invoke(command, window, cx)))
        };
        let nav = div()
            .flex()
            .flex_col()
            .bg(p.panel)
            .p_3()
            .gap_3()
            .flex_shrink_0()
            .when(narrow, |nav| nav.w_full().max_h(rems(16.)))
            .when(!narrow, |nav| {
                nav.w(rems(14.)).border_r_1().border_color(p.line)
            })
            .when(!narrow, |nav| {
                nav.child(
                    div()
                        .p_3()
                        .font_weight(FontWeight::BOLD)
                        .text_lg()
                        .child("Rust Tools Suite"),
                )
            })
            .child(
                div()
                    .id("tools")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_h_0()
                    .map(|el| desktop_ui::focus_scroll(el, &self.navigation))
                    .children(ActiveTool::all().map(|tool| {
                        control(tool.storage_key(), tool.label(lang), Command::Select(tool))
                            .justify_start()
                            .flex_shrink_0()
                            .bg(p.panel)
                            .border_color(p.panel)
                            .when(tool == app.active, |item| {
                                item.bg(p.selected)
                                    .text_color(p.accent)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                    })),
            )
            .when(!narrow, |nav| {
                nav.child(
                    div()
                        .px_3()
                        .text_sm()
                        .text_color(p.muted)
                        .child(lang.tr("Ctrl+Tab 切换工具", "Ctrl+Tab to switch tools")),
                )
            });
        let header = row()
            .justify_between()
            .child(
                row()
                    .when(narrow, |r| {
                        r.child(control("menu", lang.tr("工具", "Tools"), Command::Menu))
                    })
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(app.active.label(lang)),
                    ),
            )
            .child(
                row()
                    .child(control(
                        "language",
                        lang.toggle().label().into(),
                        Command::ToggleLanguage,
                    ))
                    .child(control(
                        "theme",
                        if app.dark_mode {
                            lang.tr("浅色", "Light")
                        } else {
                            lang.tr("深色", "Dark")
                        },
                        Command::ToggleTheme,
                    ))
                    .when(!operations.is_empty(), |r| {
                        r.child(control(
                            "editor",
                            lang.tr("完整编辑器", "Full editor"),
                            Command::Editor,
                        ))
                    }),
            );
        let mut work = div()
            .id("work")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap_4()
            .map(|el| desktop_ui::focus_scroll(el, &self.content))
            .when(narrow, |work| work.p_3())
            .when(!narrow, |work| work.p_6())
            .child(header);
        if operations.is_empty() {
            let hint = if app.active == ActiveTool::At32BootEntry {
                lang.tr(
                    "在完整编辑器中选择串口、波特率和密钥文件。",
                    "Choose the serial port, baud rate and key file in the full editor.",
                )
            } else {
                lang.tr(
                    "在完整编辑器中查看令牌内容并验证签名。",
                    "Inspect the token and verify its signature in the full editor.",
                )
            };
            work = work.child(div().text_color(p.muted).child(hint)).child(
                row().child(
                    control(
                        "editor",
                        lang.tr("打开完整编辑器", "Open full editor"),
                        Command::Editor,
                    )
                    .bg(p.accent)
                    .text_color(p.on_accent),
                ),
            );
        } else {
            if let Some(pattern) = app.pattern() {
                work = work.child(
                    row()
                        .child(control(
                            "paste-pattern",
                            lang.tr("粘贴正则表达式", "Paste pattern"),
                            Command::PastePattern,
                        ))
                        .child(
                            div()
                                .font_family("Consolas")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(preview(pattern)),
                        ),
                );
            }
            let actions = row().children(operations.into_iter().enumerate().map(
                |(index, (label, op))| {
                    button(("operation", index), label, p)
                        .when(index == 0, |b| b.bg(p.accent).text_color(p.on_accent))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.invoke(Command::Run(op), window, cx)
                        }))
                },
            ));
            let input_actions = row()
                .child(control(
                    "paste",
                    if app.active == ActiveTool::UuidBatch {
                        lang.tr("粘贴数量", "Paste count")
                    } else {
                        lang.tr("粘贴", "Paste")
                    },
                    Command::Paste,
                ))
                .when(app.active_tool_supports_input_file(), |r| {
                    r.child(control(
                        "open",
                        lang.tr("打开文件", "Open file"),
                        Command::Open,
                    ))
                    .child(control(
                        "sample",
                        lang.tr("加载示例", "Use sample"),
                        Command::Sample,
                    ))
                })
                .child(control("clear", lang.tr("清空", "Clear"), Command::Clear));
            let output = app.active_output_text();
            let input_title = if app.active == ActiveTool::UuidBatch {
                lang.tr("生成数量 (1–1000)", "Quantity (1–1000)")
            } else {
                lang.tr("输入预览", "Input preview")
            };
            let mut output_title = lang.tr("输出", "Output");
            if app.active == ActiveTool::Checksum && output.is_some() {
                output_title.push_str(" · ");
                output_title.push_str(app.checksum.algo.label());
            }
            let output_actions = row()
                .child(control(
                    "copy",
                    lang.tr("复制结果", "Copy result"),
                    Command::Copy,
                ))
                .child(control("save", lang.tr("另存为", "Save as"), Command::Save));
            let input = pane(
                "input",
                input_title,
                app.input_preview(),
                lang.tr(
                    "按 Ctrl+V 粘贴文本，或打开文件。",
                    "Press Ctrl+V to paste text or open a file.",
                ),
                input_actions,
                p,
            );
            let result = pane(
                "output",
                output_title,
                output.as_deref().unwrap_or_default(),
                lang.tr(
                    "选择上方操作查看结果。",
                    "Choose an operation above to see the result.",
                ),
                output_actions,
                p,
            );
            work = work.child(actions).child(
                div()
                    .flex()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .when(stack, |panes| panes.flex_col().min_h(rems(34.)))
                    .when(!stack, |panes| panes.min_h(rems(19.)))
                    .child(input)
                    .child(result),
            );
        }
        work = work
            .when_some(self.warning.clone(), |work, warning| {
                work.child(div().text_color(p.danger).child(warning))
            })
            .child(
                div()
                    .text_sm()
                    .min_h(rems(1.5))
                    .text_color(p.muted)
                    .child(app.status_message.clone()),
            );
        div()
            .id("workspace")
            .size_full()
            .flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .bg(p.bg)
            .text_color(p.text)
            .text_base()
            .font_family("Microsoft YaHei UI")
            .when(narrow, |root| root.flex_col())
            .when(!narrow || self.menu_open, |root| root.child(nav))
            .child(work)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_uuid_count_validates_before_replacing_results() {
        let mut tool = UuidBatchTool::default();
        assert!(paste_uuid_count(&mut tool, " 1\n"));
        tool.generate(Language::En);
        let output = tool.output_text().unwrap().to_owned();
        for invalid in ["0", "1001", "-5", "1.5", "", "text"] {
            assert!(!paste_uuid_count(&mut tool, invalid));
            assert_eq!(tool.count, "1");
            assert_eq!(tool.output_text(), Some(output.as_str()));
        }
        assert!(paste_uuid_count(&mut tool, "1000"));
        assert_eq!(tool.count, "1000");
        assert!(tool.output_text().is_none());
    }

    #[test]
    fn preview_preserves_utf8_and_limits_large_pastes() {
        let value = "中文".repeat(2048);
        assert_eq!(preview(&value), value);
        assert_eq!(preview(&format!("{value}尾")), format!("{value}…"));
    }

    #[test]
    fn tool_actions_are_labelled_in_both_languages() {
        for tool in ActiveTool::all() {
            let zh = tool.operations(Language::Zh);
            let en = tool.operations(Language::En);
            assert_eq!(zh.len(), en.len());
            assert_eq!(
                zh.is_empty(),
                matches!(tool.storage_key(), "at32_boot_entry" | "jwt_inspector")
            );
            assert!(zh.iter().chain(&en).all(|(label, _)| !label.is_empty()));
        }
    }
}
