use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, ClickEvent, ElementId, Image, ImageFormat, Window, div, img, prelude::*, px, svg,
};

use bangla_gui_support::logo::{SHADHIN_SVG, render_shadhin_png};
use bangla_gui_support::theme::ThemePalette;

static SHADHIN_FULLCOLOR_LOGO: LazyLock<Option<Arc<Image>>> = LazyLock::new(|| {
    let png = render_shadhin_png(128).ok()?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
});

/// Renders the shared pure-vector `shadhin.svg` emblem cleanly in full color at `size_px` x `size_px`.
pub fn shadhin_svg_logo(size_px: f32) -> AnyElement {
    if let Some(image) = SHADHIN_FULLCOLOR_LOGO.as_ref() {
        img(image.clone())
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .into_any_element()
    } else {
        svg()
            .data(SHADHIN_SVG)
            .w(px(size_px))
            .h(px(size_px))
            .text_color(gpui::white())
            .flex_shrink_0()
            .into_any_element()
    }
}

/// Renders a crisp inline stroke SVG icon tinted with `color`.
pub fn ui_icon(svg_data: &'static str, size_px: f32, color: gpui::Rgba) -> AnyElement {
    svg()
        .data(svg_data.as_bytes())
        .w(px(size_px))
        .h(px(size_px))
        .text_color(color)
        .flex_shrink_0()
        .into_any_element()
}

/// Renders a compact status indicator pill (`● Label`).
pub fn status_dot_pill(
    label: impl Into<gpui::SharedString>,
    dot_color: gpui::Rgba,
    palette: &ThemePalette,
) -> gpui::Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(palette.bg_elevated)
        .border_1()
        .border_color(palette.border)
        .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(dot_color))
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(palette.text_secondary)
                .child(label.into()),
        )
}

/// Two-option sleek segmented control (`[ English | বাংলা ]`, `[ ০-৯ | 0-9 ]`).
#[allow(clippy::too_many_arguments)]
pub fn segmented_toggle(
    id_prefix: &'static str,
    left_label: impl Into<gpui::SharedString>,
    right_label: impl Into<gpui::SharedString>,
    left_active: bool,
    palette: &ThemePalette,
    on_left: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_right: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Div {
    type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static>;
    let seg = |suffix: &'static str, label: gpui::SharedString, active: bool, cb: ClickHandler| {
        div()
            .id(ElementId::Name(format!("{id_prefix}-{suffix}").into()))
            .px_2p5()
            .py_1()
            .rounded_sm()
            .cursor_pointer()
            .text_xs()
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .bg(if active {
                palette.accent_soft
            } else {
                gpui::rgba(0x00000000)
            })
            .text_color(if active {
                palette.accent
            } else {
                palette.text_secondary
            })
            .border_1()
            .border_color(if active {
                palette.accent
            } else {
                gpui::rgba(0x00000000)
            })
            .hover(|s| s.text_color(palette.text_primary))
            .on_click(move |ev, win, cx| cb(ev, win, cx))
            .child(label)
    };
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .p(px(2.))
        .rounded_md()
        .bg(palette.bg_input)
        .border_1()
        .border_color(palette.border)
        .child(seg(
            "left",
            left_label.into(),
            left_active,
            Box::new(on_left),
        ))
        .child(seg(
            "right",
            right_label.into(),
            !left_active,
            Box::new(on_right),
        ))
}

/// Styled rounded section container with crisp header and subtitle.
pub fn section_card(
    title: &'static str,
    subtitle: Option<&'static str>,
    palette: &ThemePalette,
) -> gpui::Div {
    let mut header = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_0p5()
        .pb_2()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .w_full()
                .min_w_0()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text_primary)
                .child(title),
        );
    if let Some(sub) = subtitle {
        header = header.child(
            div()
                .w_full()
                .min_w_0()
                .text_xs()
                .text_color(palette.text_secondary)
                .child(sub),
        );
    }

    div()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_2()
        .p_3p5()
        .rounded_lg()
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border)
        .child(header)
}

/// Interactive Avro checkbox / switch row.
pub fn toggle_row(
    id: impl Into<ElementId>,
    title: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    checked: bool,
    palette: &ThemePalette,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let pill_bg = if checked {
        palette.accent
    } else {
        palette.bg_elevated
    };
    let pill_border = if checked {
        palette.accent
    } else {
        palette.border
    };
    let title: gpui::SharedString = title.into();
    let description: gpui::SharedString = description.into();

    div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_2p5()
        .py_1p5()
        .rounded_md()
        .cursor_pointer()
        .hover(|s| s.bg(palette.bg_elevated))
        .on_click(on_toggle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(title),
                )
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(description),
                    )
                }),
        )
        .child(
            div()
                .w(px(38.))
                .h(px(22.))
                .flex_shrink_0()
                .p(px(2.))
                .flex()
                .items_center()
                .when(checked, |d| d.justify_end())
                .when(!checked, |d| d.justify_start())
                .rounded_full()
                .bg(pill_bg)
                .border_1()
                .border_color(pill_border)
                .child(div().w(px(16.)).h(px(16.)).rounded_full().bg(if checked {
                    palette.text_on_accent
                } else {
                    palette.text_secondary
                })),
        )
}

/// Interactive Avro radio option row.
pub fn radio_row(
    id: impl Into<ElementId>,
    title: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    selected: bool,
    palette: &ThemePalette,
    on_select: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let title: gpui::SharedString = title.into();
    let description: gpui::SharedString = description.into();

    div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap_3()
        .px_2p5()
        .py_2()
        .rounded_md()
        .cursor_pointer()
        .bg(if selected {
            palette.accent_soft
        } else {
            gpui::rgba(0x00000000)
        })
        .border_1()
        .border_color(if selected {
            palette.accent
        } else {
            gpui::rgba(0x00000000)
        })
        .hover(|s| s.bg(palette.bg_elevated))
        .on_click(on_select)
        .child(
            div()
                .w(px(18.))
                .h(px(18.))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    palette.accent
                } else {
                    palette.border
                })
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |d| {
                    d.child(
                        div()
                            .w(px(10.))
                            .h(px(10.))
                            .rounded_full()
                            .bg(palette.accent),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(title),
                )
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(description),
                    )
                }),
        )
}

/// Primary or subtle pill action button.
pub fn action_button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    primary: bool,
    palette: &ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let label: gpui::SharedString = label.into();
    div()
        .id(id)
        .flex_shrink_0()
        .px_3p5()
        .py_1p5()
        .rounded_md()
        .cursor_pointer()
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .bg(if primary {
            palette.accent
        } else {
            palette.bg_elevated
        })
        .text_color(if primary {
            palette.text_on_accent
        } else {
            palette.text_primary
        })
        .border_1()
        .border_color(if primary {
            palette.accent
        } else {
            palette.border
        })
        .hover(|s| {
            s.bg(if primary {
                palette.accent_hover
            } else {
                palette.bg_keycap_hover
            })
        })
        .on_click(on_click)
        .child(label)
}

/// Compact pill chip selector button.
pub fn pill_chip(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    active: bool,
    palette: &ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let label: gpui::SharedString = label.into();
    div()
        .id(id)
        .flex_shrink_0()
        .px_2p5()
        .py_1()
        .rounded_full()
        .cursor_pointer()
        .text_xs()
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .bg(if active {
            palette.accent_soft
        } else {
            palette.bg_elevated
        })
        .text_color(if active {
            palette.accent
        } else {
            palette.text_secondary
        })
        .border_1()
        .border_color(if active {
            palette.accent
        } else {
            palette.border
        })
        .hover(|s| s.text_color(palette.text_primary))
        .on_click(on_click)
        .child(label)
}

/// Numeric `- / value / +` stepper row matching transparency / candidate limit sliders cleanly.
pub fn numeric_stepper(
    id_prefix: &'static str,
    label: &'static str,
    value_label: impl Into<gpui::SharedString>,
    palette: &ThemePalette,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let value_label: gpui::SharedString = value_label.into();
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2p5()
        .px_2p5()
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w(px(160.))
                .text_sm()
                .text_color(palette.text_primary)
                .child(label),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_2()
                .child(action_button(
                    ElementId::Name(format!("{id_prefix}-dec").into()),
                    "-",
                    false,
                    palette,
                    on_dec,
                ))
                .child(
                    div()
                        .min_w(px(64.))
                        .text_center()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(value_label),
                )
                .child(action_button(
                    ElementId::Name(format!("{id_prefix}-inc").into()),
                    "+",
                    false,
                    palette,
                    on_inc,
                )),
        )
        .into_any_element()
}

/// Informational / warning callout banner.
pub fn info_banner(
    text: impl Into<gpui::SharedString>,
    is_warning: bool,
    palette: &ThemePalette,
) -> AnyElement {
    let accent = if is_warning {
        palette.warning
    } else {
        palette.accent
    };
    let bg = if is_warning {
        gpui::rgba(0xf59e0b1f)
    } else {
        palette.accent_soft
    };
    let text: gpui::SharedString = text.into();

    div()
        .w_full()
        .min_w_0()
        .p_3()
        .rounded_md()
        .bg(bg)
        .border_1()
        .border_color(accent)
        .text_xs()
        .text_color(palette.text_primary)
        .child(text)
        .into_any_element()
}
