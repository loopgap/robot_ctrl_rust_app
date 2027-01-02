use crate::app::AppState;
use crate::i18n::{Language, Tr};
use crate::views::ui_kit::{page_header, section_title, settings_card};
use egui::{self, RichText, Ui};
use egui_plot::{Line, Plot, PlotPoints};

const NN_LABEL_WIDTH: f32 = 120.0;

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    page_header(ui, Tr::tab_nn_tuning(lang), "nn");

    settings_card(ui, |ui| {
        section_title(ui, Tr::training_controls(lang));
        ui.label(
            RichText::new(if lang == Language::Chinese {
                format!(
                    "已训练 {} 轮 · 损失记录 {} 条",
                    state.control.nn.training_epochs,
                    state.control.nn.loss_history.len()
                )
            } else {
                format!(
                    "{} training epochs · {} loss records",
                    state.control.nn.training_epochs,
                    state.control.nn.loss_history.len()
                )
            })
            .color(theme.text_secondary),
        );

        ui.horizontal(|ui| {
            ui.label(format!("{}:", Tr::learning_rate(lang)));
            ui.add(
                egui::TextEdit::singleline(&mut state.ui.nn_learning_rate_text)
                    .desired_width(110.0),
            );
            if let Ok(lr) = state.ui.nn_learning_rate_text.parse::<f64>() {
                state.control.nn.learning_rate = lr;
            }
        });

        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);

            if ui
                .button(RichText::new(Tr::train_step(lang)).size(14.0))
                .clicked()
            {
                state.control.nn_train_step();
            }

            if ui
                .button(
                    RichText::new(if lang == Language::Chinese {
                        "训练 10 次"
                    } else {
                        Tr::train_x10_btn(lang)
                    })
                    .size(14.0),
                )
                .clicked()
            {
                for _ in 0..10 {
                    state.control.nn_train_step();
                }
            }

            if ui
                .button(
                    RichText::new(if lang == Language::Chinese {
                        "训练 100 次"
                    } else {
                        Tr::train_x100_btn(lang)
                    })
                    .size(14.0),
                )
                .clicked()
            {
                for _ in 0..100 {
                    state.control.nn_train_step();
                }
            }

            ui.checkbox(&mut state.ui.nn_auto_train, Tr::auto_train(lang));
        });

        if state.ui.nn_auto_train && state.control.is_running {
            state.ui.nn_train_frame_counter += 1;
            if state.ui.nn_train_frame_counter.is_multiple_of(10) {
                state.control.nn_train_step();
            }
        }

        ui.collapsing(Tr::network_arch(lang), |ui| {
            let arch: Vec<String> = state
                .control
                .nn
                .layers
                .iter()
                .enumerate()
                .map(|(i, layer)| {
                    if i == 0 {
                        format!(
                            "{}\u{2192}{} ({:?})",
                            layer.weights[0].len(),
                            layer.weights.len(),
                            layer.activation
                        )
                    } else {
                        format!("\u{2192}{} ({:?})", layer.weights.len(), layer.activation)
                    }
                })
                .collect();
            ui.label(arch.join(" "));
        });

        if !state.control.nn.loss_history.is_empty() {
            ui.separator();
            section_title(ui, Tr::training_loss(lang));
            let loss_points: PlotPoints = state
                .control
                .nn
                .loss_history
                .iter()
                .enumerate()
                .map(|(i, &loss)| [i as f64, loss])
                .collect();

            let loss_line = Line::new(Tr::loss_label(lang), loss_points)
                .color(theme.accent_orange)
                .width(1.5_f32);

            Plot::new("loss_plot")
                .height(170.0)
                .allow_drag(false)
                .allow_zoom(false)
                .show_axes(true)
                .show(ui, |plot_ui| {
                    plot_ui.line(loss_line);
                });

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "{}: {:.6}",
                    Tr::current_loss_label(lang),
                    state.control.nn.loss_history.last().unwrap_or(&0.0)
                ))
                .size(12.0)
                .color(theme.accent_orange),
            );
        } else {
            ui.label(RichText::new(Tr::no_training_data(lang)).color(theme.text_secondary));
        }
    });

    ui.add_space(10.0);

    settings_card(ui, |ui| {
        section_title(ui, Tr::suggested_params(lang));

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 8.0);

            if ui
                .button(RichText::new(Tr::predict(lang)).size(14.0))
                .clicked()
            {
                state.control.nn_suggest_params();
            }

            if ui
                .add_enabled(
                    state.control.has_nn_suggestion(),
                    egui::Button::new(
                        RichText::new(Tr::apply_suggested(lang))
                            .size(14.0)
                            .color(theme.status_ok),
                    ),
                )
                .clicked()
            {
                state.apply_nn_params();
            }
        });

        ui.add_space(10.0);

        egui::Grid::new("nn_suggest_grid")
            .num_columns(4)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new(Tr::parameter(lang)).strong());
                ui.label(RichText::new(Tr::current(lang)).strong());
                ui.label(
                    RichText::new(Tr::suggested(lang))
                        .strong()
                        .color(theme.status_info),
                );
                ui.label(RichText::new(Tr::delta(lang)).strong());
                ui.end_row();

                param_row(
                    ui,
                    "Kp",
                    state.control.pid().kp,
                    state
                        .control
                        .has_nn_suggestion()
                        .then_some(state.control.nn_suggested_kp),
                    &theme,
                );
                param_row(
                    ui,
                    "Ki",
                    state.control.pid().ki,
                    state
                        .control
                        .has_nn_suggestion()
                        .then_some(state.control.nn_suggested_ki),
                    &theme,
                );
                param_row(
                    ui,
                    "Kd",
                    state.control.pid().kd,
                    state
                        .control
                        .has_nn_suggestion()
                        .then_some(state.control.nn_suggested_kd),
                    &theme,
                );
            });
    });

    ui.add_space(10.0);

    settings_card(ui, |ui| {
        section_title(ui, Tr::llm_api_tuning(lang));
        let stacked = ui.available_width() < 520.0;
        let field_width = if stacked {
            ui.available_width()
        } else {
            ui.available_width() - NN_LABEL_WIDTH - 18.0
        }
        .clamp(0.0, 520.0);

        egui::Grid::new("llm_tuning_grid")
            .num_columns(if stacked { 1 } else { 2 })
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                ui.add_sized(
                    [NN_LABEL_WIDTH, 20.0],
                    egui::Label::new(Tr::api_url_label(lang)),
                );
                if stacked {
                    ui.end_row();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut state.ui.llm_api_url)
                        .desired_width(field_width),
                );
                ui.end_row();

                ui.add_sized(
                    [NN_LABEL_WIDTH, 20.0],
                    egui::Label::new(Tr::model_label(lang)),
                );
                if stacked {
                    ui.end_row();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut state.ui.llm_model_name)
                        .desired_width(field_width),
                );
                ui.end_row();

                ui.add_sized(
                    [NN_LABEL_WIDTH, 20.0],
                    egui::Label::new(Tr::api_key_label(lang)),
                );
                if stacked {
                    ui.end_row();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut state.ui.llm_api_key)
                        .password(true)
                        .desired_width(field_width),
                );
                ui.end_row();
            });

        ui.horizontal_wrapped(|ui| {
            let llm_btn = ui.add_enabled(
                !state.ui.llm_loading,
                egui::Button::new(RichText::new(Tr::llm_suggest_btn(lang)).size(14.0)),
            );
            if llm_btn.clicked() {
                state.llm_suggest_params();
            }
            if ui
                .add_enabled(
                    state.control.has_nn_suggestion(),
                    egui::Button::new(RichText::new(Tr::apply_suggested(lang)).size(14.0)),
                )
                .clicked()
            {
                state.apply_nn_params();
            }
        });

        if state.ui.llm_loading {
            ui.add_space(8.0);
            ui.label(
                RichText::new(Tr::llm_loading_text(lang))
                    .size(12.0)
                    .italics()
                    .color(theme.text_secondary),
            );
            let time = ui.ctx().input(|i| i.time);
            crate::views::ui_kit::skeleton_lines(ui, 3, &theme, time);
        } else if !state.ui.llm_last_response.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(Tr::llm_analysis_label(lang)).strong());
            ui.label(RichText::new(&state.ui.llm_last_response).color(theme.status_info));
        }
    });

    ui.add_space(12.0);

    if state.control.state_history.len() >= 10 {
        ui.collapsing(Tr::input_features(lang), |ui| {
            ui.add_space(4.0);
            let errors: Vec<f64> = state
                .control
                .state_history
                .iter()
                .map(|s| s.error)
                .collect();
            let features = crate::models::NeuralNetwork::extract_features(&errors);
            let labels = if lang == Language::Chinese {
                ["平均误差", "标准差", "振荡", "超调", "稳态误差", "上升时间"]
            } else {
                [
                    "Mean Error",
                    "Std Dev",
                    "Oscillation",
                    "Overshoot",
                    "Steady State",
                    "Rise Time",
                ]
            };
            egui::Grid::new("features_grid")
                .num_columns(2)
                .spacing([20.0, 6.0])
                .show(ui, |ui| {
                    for (label, &val) in labels.iter().zip(features.iter()) {
                        ui.label(*label);
                        ui.label(RichText::new(format!("{:.4}", val)).monospace());
                        ui.end_row();
                    }
                });
        });
    }
}

fn param_row(
    ui: &mut Ui,
    name: &str,
    current: f64,
    suggested: Option<f64>,
    theme: &crate::views::ui_kit::AppTheme,
) {
    ui.label(name);
    ui.label(RichText::new(format!("{:.4}", current)).monospace());
    let Some(suggested) = suggested else {
        ui.label(RichText::new("—").color(theme.text_muted));
        ui.label(RichText::new("—").color(theme.text_muted));
        ui.end_row();
        return;
    };
    let delta = suggested - current;
    let delta_color = if delta.abs() < 0.001 {
        theme.text_muted
    } else if delta > 0.0 {
        theme.data_positive
    } else {
        theme.data_negative
    };

    ui.label(
        RichText::new(format!("{:.4}", suggested))
            .monospace()
            .color(theme.status_info),
    );
    ui.label(
        RichText::new(format!("{:+.4}", delta))
            .monospace()
            .color(delta_color),
    );
    ui.end_row();
}
