use crate::{app::AppState, i18n::Tr, models::RobotState, services::ConnectionProvider};
use desktop_ui::Palette;
use gpui::{canvas, div, fill, point, prelude::*, px, size, Bounds, FontWeight, PathBuilder};

fn current_trace(history: &[RobotState]) -> (Vec<f32>, f64) {
    let samples = &history[history.len().saturating_sub(240)..];
    let peak = samples
        .iter()
        .map(|s| s.current.abs())
        .filter(|value| value.is_finite())
        .fold(0.01, f64::max);
    // Preserve gaps in the serial stream instead of drawing through invalid readings.
    let values = samples.iter().map(|s| (s.current / peak) as f32).collect();
    (values, peak)
}

fn reading(value: Option<f64>) -> String {
    match value {
        Some(x) if !x.is_finite() => "—".into(),
        Some(x) if x.abs() >= 10_000.0 => format!("{x:.2e}"),
        Some(x) => format!("{x:.2}"),
        None => "—".into(),
    }
}

pub(super) fn telemetry(state: &AppState, p: Palette, narrow: bool) -> impl IntoElement {
    let lang = state.lang();
    let history = &state.control.state_history;
    let latest = history.last();
    let connected = state.conn.serial.is_connected();
    let (values, peak) = current_trace(history);
    let count = values.iter().filter(|v| v.is_finite()).count();
    let graph = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let left = bounds.left() + px(4.);
            let width = bounds.size.width - px(8.);
            let center = bounds.top() + bounds.size.height * 0.5;
            let radius = bounds.size.height * 0.5 - px(10.);
            let columns = if narrow { 6 } else { 12 };
            for i in 0..=columns {
                let x = left + width * (i as f32 / columns as f32);
                let line = Bounds::new(point(x, center - radius), size(px(1.), radius * 2.));
                window.paint_quad(fill(line, p.line.opacity(0.6)));
            }
            for i in -2..=2 {
                let y = center + radius * (i as f32 * 0.5);
                let line = Bounds::new(point(left, y), size(width, px(1.)));
                let color = if i == 0 {
                    p.muted.opacity(0.55)
                } else {
                    p.line
                };
                window.paint_quad(fill(line, color));
            }
            if count == 0 {
                return;
            }
            let mut trace = PathBuilder::stroke(px(2.));
            let span = values.len().saturating_sub(1).max(1) as f32;
            for (i, &value) in values.iter().enumerate() {
                if !value.is_finite() {
                    continue;
                }
                let x = left + width * (i as f32 / span);
                let y = center - radius * value;
                let start = i == 0 || !values[i - 1].is_finite();
                if start {
                    trace.move_to(point(x, y));
                } else {
                    trace.line_to(point(x, y));
                }
                if i + 1 == values.len() || (start && !values[i + 1].is_finite()) {
                    let dot = Bounds::new(point(x - px(3.), y - px(3.)), size(px(6.), px(6.)));
                    window.paint_quad(fill(dot, p.accent).corner_radii(px(3.)));
                }
            }
            if let Ok(path) = trace.build() {
                window.paint_path(path, p.accent);
            }
        },
    );

    let mut caption = format!("{}  {count}", Tr::last_samples(lang));
    if let Some(s) = latest {
        caption.push_str(&format!("   ·   {}", s.timestamp.format("%H:%M:%S")));
        if !connected {
            caption.push_str(&format!("   ·   {}", Tr::disconnected(lang)));
        }
    }
    let stats = [
        (Tr::position(lang), latest.map(|s| s.position), ""),
        (Tr::velocity(lang), latest.map(|s| s.velocity), ""),
        (Tr::temperature(lang), latest.map(|s| s.temperature), " °C"),
    ];
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_w_0()
        .w_full()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(p.panel)
        .border_1()
        .border_color(p.line)
        .text_sm()
        .text_color(p.muted)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_color(p.text)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Tr::serial_current(lang))
                        .child(
                            div()
                                .text_xl()
                                .child(format!("{} A", reading(latest.map(|s| s.current)))),
                        ),
                )
                .child(caption),
        )
        .child(
            div()
                .flex()
                .h(px(if narrow { 132. } else { 160. }))
                .gap_2()
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .justify_between()
                            .font_family("Consolas")
                            .text_xs()
                            .line_height(px(20.))
                            .child(reading(Some(peak)))
                            .child("0")
                            .child(reading(Some(-peak))),
                    )
                })
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(graph.absolute().inset_0().size_full())
                        .when(count == 0, |el| {
                            el.child(
                                div()
                                    .relative()
                                    .mx_3()
                                    .px_3()
                                    .py_2()
                                    .bg(p.panel)
                                    .text_center()
                                    .child(if connected {
                                        Tr::waiting_for_samples(lang)
                                    } else {
                                        Tr::connect_for_samples(lang)
                                    }),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .justify_between()
                .children(stats.into_iter().map(|(label, value, unit)| {
                    div()
                        .flex()
                        .when(narrow, |el| el.flex_col())
                        .gap_x_2()
                        .child(label)
                        .child(
                            div()
                                .text_color(p.text)
                                .font_family("Consolas")
                                .child(format!("{}{unit}", reading(value))),
                        )
                })),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_scales_only_recent_finite_samples_and_keeps_gaps() {
        let mut frames = vec![RobotState::default(); 241];
        frames[0].current = 100.0;
        frames[1].current = -4.0;
        frames[2].current = f64::NAN;
        frames[240].current = 2.0;
        let (trace, peak) = current_trace(&frames);
        assert_eq!(peak, 4.0);
        assert_eq!(trace.len(), 240);
        assert_eq!(trace[0], -1.0);
        assert!(trace[1].is_nan());
        assert_eq!(trace[239], 0.5);
        assert_eq!(current_trace(&frames[3..4]).0, [0.0]);
        assert!(current_trace(&[]).0.is_empty());
    }
}
