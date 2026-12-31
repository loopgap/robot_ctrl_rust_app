//! Shared Windows workbench controls and handoff to the full editors.
#![cfg(windows)]

use gpui::{
    div, prelude::*, px, rgb, size, App, Application, Bounds, Context, Div, ElementId,
    GraphicalEnvironment, Hsla, Modifiers, Pixels, Role, ScrollHandle, SharedString, Stateful,
    TitlebarOptions, Window, WindowBounds, WindowOptions, WindowingRequest,
};
use gpui_platform_windows::WindowsPlatform;
use std::{cell::Cell, rc::Rc, sync::mpsc};

/// Return the original model if window creation fails, or the live model when the
/// user requests the full editor. A normal close ends the session.
pub fn run<M: 'static, V: Render + 'static>(
    title: &'static str,
    model: M,
    create: impl FnOnce(M, mpsc::Sender<M>, &mut Window, &mut Context<V>) -> V + 'static,
) -> Option<M> {
    let platform = match WindowsPlatform::new(false) {
        Ok(platform) => platform,
        Err(error) => {
            eprintln!("{title}: {error:#}");
            return Some(model);
        }
    };
    let pending = Rc::new(Cell::new(Some(model)));
    let initial = pending.clone();
    let (handoff, editor) = mpsc::channel();
    // GPUI's eager D3D11 setup panics on failure. An explicit request returns the error.
    let application =
        Application::with_platform(Rc::new(platform)).with_windowing(WindowingRequest::Headless);
    application.run(move |cx: &mut App| {
        let windowing =
            cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()));
        cx.intercept_keystrokes(|event, window, cx| {
            let key = &event.keystroke;
            if key.key == "tab" {
                if key.modifiers == Modifiers::none() {
                    window.focus_next(cx);
                } else if key.modifiers == Modifiers::shift() {
                    window.focus_prev(cx);
                } else {
                    return;
                }
                if let Some(focus) = window.focused(cx) {
                    focus.dispatch_action(&RevealFocus::default(), window, cx);
                }
                cx.stop_propagation();
            }
        })
        .detach();

        let mut viewport = size(px(1240.), px(800.));
        if let Some(display) = cx.primary_display() {
            let screen = display.bounds().size;
            viewport.width = viewport.width.min(screen.width * 0.94);
            viewport.height = viewport.height.min(screen.height * 0.9);
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, viewport, cx))),
            window_min_size: Some(size(px(360.), px(460.))),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.spawn(async move |cx| {
            let opening = async {
                windowing.await?;
                cx.open_window(options, move |window, cx| {
                    let model = initial.take().expect("the root view is created once");
                    cx.new(|cx| create(model, handoff, window, cx))
                })
                .await
            };
            if let Err(error) = opening.await {
                eprintln!("{title}: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    pending.take().or_else(|| editor.try_recv().ok())
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub panel: Hsla,
    pub raised: Hsla,
    pub line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub selected: Hsla,
    pub danger: Hsla,
    pub on_accent: Hsla,
}

impl Palette {
    pub fn new(dark: bool, high_contrast: bool) -> Self {
        let mut colors = if dark {
            Self {
                bg: rgb(0x0e151e).into(),
                panel: rgb(0x151f2b).into(),
                raised: rgb(0x202e3d).into(),
                line: rgb(0x304050).into(),
                text: rgb(0xf0f5fa).into(),
                muted: rgb(0xa6b6c8).into(),
                accent: rgb(0x5adbc1).into(),
                selected: rgb(0x183c3e).into(),
                danger: rgb(0xff8d8f).into(),
                on_accent: rgb(0x081e22).into(),
            }
        } else {
            Self {
                bg: rgb(0xf3f6f9).into(),
                panel: rgb(0xffffff).into(),
                raised: rgb(0xe9eff4).into(),
                line: rgb(0xcbd6df).into(),
                text: rgb(0x162738).into(),
                muted: rgb(0x4c6072).into(),
                accent: rgb(0x006652).into(),
                selected: rgb(0xd6f1e9).into(),
                danger: rgb(0xab2434).into(),
                on_accent: rgb(0xffffff).into(),
            }
        };
        if high_contrast {
            colors.line = colors.muted;
            colors.muted = colors.text;
            colors.bg = if dark { gpui::black() } else { gpui::white() };
        }
        colors
    }
}

/// Match the saved desktop zoom while keeping text readable at the low end.
pub fn rem_size(percent: u32) -> gpui::Pixels {
    let scale = percent as f32;
    px(if percent < 150 {
        14. + (scale - 100.) / 25.
    } else {
        16. * scale / 150.
    })
}

// A button may be several rows deep, so its index in the scrolling div is insufficient.
// Bubble its rendered bounds to the nearest scroll region only on keyboard traversal.
#[derive(Clone, Default, PartialEq, gpui::Action)]
#[action(namespace = desktop_ui, no_json, no_register)]
struct RevealFocus(Cell<Option<Bounds<Pixels>>>);

fn reveal_delta(view: Bounds<Pixels>, button: Bounds<Pixels>) -> Pixels {
    if button.top() < view.top() {
        view.top() - button.top()
    } else if button.bottom() > view.bottom() {
        view.bottom() - button.bottom()
    } else {
        px(0.)
    }
}

/// Keep tabbed buttons visible without resetting manual scrolling on repaint.
pub fn focus_scroll(el: Stateful<Div>, handle: &ScrollHandle) -> Stateful<Div> {
    let handle = handle.clone();
    el.overflow_y_scroll()
        .track_scroll(&handle)
        .on_action(move |action: &RevealFocus, _, _| {
            if let Some(bounds) = action.0.get() {
                let mut offset = handle.offset();
                offset.y += reveal_delta(handle.bounds(), bounds);
                handle.set_offset(offset);
            }
        })
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: Palette,
) -> Stateful<Div> {
    let label = label.into();
    let bounds = ScrollHandle::new();
    div()
        .id(id)
        .track_scroll(&bounds)
        .on_action(move |action: &RevealFocus, _, cx| {
            action.0.set(Some(bounds.bounds()));
            cx.propagate();
        })
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_h(gpui::rems(2.25))
        .px_3()
        .py_1()
        .border_2()
        .border_color(gpui::transparent_black())
        .rounded_md()
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(p.text)
        .bg(p.raised)
        .cursor_pointer()
        .hover(|style| style.border_color(p.muted))
        .focus_visible(|style| style.border_color(p.text))
        .active(|style| style.opacity(0.8))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_reveals_only_the_clipped_part_of_a_button() {
        let bounds =
            |y, height| Bounds::new(gpui::point(px(0.), px(y)), size(px(120.), px(height)));
        let view = bounds(80., 200.);
        assert_eq!(reveal_delta(view, bounds(67., 40.)), px(13.));
        assert_eq!(reveal_delta(view, bounds(240., 40.)), px(0.));
        assert_eq!(reveal_delta(view, bounds(257., 40.)), px(-17.));
    }

    #[test]
    fn zoom_increases_across_the_saved_scale_range() {
        let sizes = [100, 110, 150, 220].map(rem_size);
        assert!(sizes.windows(2).all(|pair| pair[0] < pair[1]));
    }

    fn luminance(color: Hsla) -> f32 {
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let c = color.to_rgb();
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    #[test]
    fn text_contrast_in_light_dark_and_high_contrast_modes() {
        for dark in [false, true] {
            for high in [false, true] {
                let p = Palette::new(dark, high);
                let check = |a, b| {
                    let (a, b) = (luminance(a), luminance(b));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                };
                for bg in [p.bg, p.panel, p.raised, p.selected] {
                    for fg in [p.text, p.muted, p.accent, p.danger] {
                        check(fg, bg);
                    }
                }
                check(p.on_accent, p.accent);
                check(p.on_accent, p.danger);
            }
        }
    }
}
