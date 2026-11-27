use crate::theme::UiPalette;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px,
};

pub fn panel_box(pal: UiPalette) -> gpui_kit::Div {
    v_flex()
        .p_4()
        .gap_3()
        .rounded_lg()
        .bg(pal.col(pal.panel))
        .border_1()
        .border_color(pal.col(pal.hairline))
}

pub fn brass_box(pal: UiPalette) -> gpui_kit::Div {
    v_flex()
        .p_4()
        .gap_3()
        .rounded_lg()
        .bg(pal.col(pal.panel))
        .border_1()
        .border_color(pal.col(pal.brass_border))
}

pub fn section_title(
    pal: UiPalette,
    title: impl Into<SharedString>,
    right: Option<SharedString>,
) -> AnyElement {
    h_flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xs()
                .font_semibold()
                .text_color(pal.col(pal.ink_muted))
                .child(title.into()),
        )
        .when_some(right, |this, r| {
            this.child(
                div()
                    .text_xs()
                    .text_color(pal.col(pal.brass_accent))
                    .child(r),
            )
        })
        .into_any_element()
}

pub fn hoi_stat_badge(
    pal: UiPalette,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    sub: impl Into<SharedString>,
    accent: u32,
) -> AnyElement {
    v_flex()
        .flex_1()
        .min_w(px(145.))
        .px_3()
        .py_2()
        .gap_1()
        .rounded_md()
        .bg(pal.col(pal.card_elevated))
        .border_1()
        .border_color(pal.col(pal.hairline))
        .border_t_2()
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child(label.into()),
        )
        .child(
            div()
                .text_lg()
                .font_semibold()
                .text_color(pal.col(accent))
                .child(value.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_secondary))
                .child(sub.into()),
        )
        .into_any_element()
}

pub fn progress_meter_row(
    id: &'static str,
    pal: UiPalette,
    label: impl Into<SharedString>,
    value_pct: f64,
    value_text: impl Into<SharedString>,
    color_hex: u32,
) -> AnyElement {
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(pal.col(pal.ink_secondary))
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(pal.col(color_hex))
                        .child(value_text.into()),
                ),
        )
        .child(
            Progress::new(id)
                .value(value_pct.clamp(0.0, 100.0) as f32)
                .color(pal.hsla(color_hex))
                .small(),
        )
        .into_any_element()
}

pub fn slider_control_row(
    pal: UiPalette,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    value_str: impl Into<SharedString>,
    accent: u32,
    slider: &Entity<SliderState>,
) -> AnyElement {
    v_flex()
        .gap_1()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(pal.col(pal.card_elevated))
        .border_1()
        .border_color(pal.col(pal.hairline))
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(pal.col(pal.ink_primary))
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(pal.col(accent))
                        .child(value_str.into()),
                ),
        )
        .child(
            div()
                .w_full()
                .py_1()
                .child(Slider::new(slider).horizontal()),
        )
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child(hint.into()),
        )
        .into_any_element()
}

pub fn pill_chip(
    id: impl Into<gpui_kit::ElementId>,
    pal: UiPalette,
    label: impl Into<SharedString>,
    active: bool,
    accent: u32,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let bg = if active {
        pal.hsla_alpha(accent, 0.18)
    } else {
        pal.hsla(pal.card_elevated)
    };
    let bd = if active { accent } else { pal.hairline };
    let fg = if active { accent } else { pal.ink_secondary };
    div()
        .id(id)
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(bg)
        .border_1()
        .border_color(pal.col(bd))
        .text_xs()
        .font_semibold()
        .text_color(pal.col(fg))
        .cursor_pointer()
        .on_click(move |_, win, cx| on_click(win, cx))
        .child(label.into())
        .into_any_element()
}

pub fn switch_setting_row(
    id: &'static str,
    pal: UiPalette,
    title: &'static str,
    desc: &'static str,
    checked: bool,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(pal.col(pal.card_elevated))
        .border_1()
        .border_color(pal.col(pal.hairline))
        .child(
            v_flex()
                .flex_1()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(pal.col(pal.ink_primary))
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(pal.col(pal.ink_muted))
                        .child(desc),
                ),
        )
        .child(
            Switch::new(id)
                .checked(checked)
                .color(pal.hsla(pal.accent_teal))
                .on_click(on_toggle),
        )
        .into_any_element()
}

pub fn kv_row(
    pal: UiPalette,
    key: impl Into<SharedString>,
    val: impl Into<SharedString>,
    val_col: u32,
) -> AnyElement {
    h_flex()
        .items_center()
        .justify_between()
        .py_1()
        .border_b_1()
        .border_color(pal.hsla_alpha(pal.hairline, 0.55))
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child(key.into()),
        )
        .child(
            div()
                .text_xs()
                .font_semibold()
                .text_color(pal.col(val_col))
                .child(val.into()),
        )
        .into_any_element()
}
