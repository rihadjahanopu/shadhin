use bangla_core::{CloseAction, LayoutKind};
use gpui::{div, prelude::*, px, Context, Entity, MouseButton, SharedString, Window};
use xgpui_shader::painted;

use crate::app_state::{open_layout_viewer, open_or_focus_settings, AppState, SettingsTab};
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;
use crate::ui_widgets::{action_button, shadhin_svg_logo};

/// Floating Shadhin Top Bar window featuring GPU frosted WGSL backdrop, focus opacity fade,
/// instant Mode toggle (`বাংলা` / `English`), layout selector, Viewer/Virtual Keypad launchers,
/// Settings trigger, and `Jump to System Tray` action.
pub struct TopBarWindow {
    state: Entity<AppState>,
    hovered: bool,
    confirming_exit: bool,
}

impl TopBarWindow {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            hovered: false,
            confirming_exit: false,
        }
    }
}

impl gpui::Render for TopBarWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.state.read(cx);
        let palette = st.palette();
        let bangla = st.bangla_mode;
        let active_layout = st.draft.layout;
        let voice_listening = st.voice_listening;
        let voice_rms = st.voice_rms;
        let voice_pill = if !st.voice_partial.is_empty() {
            let trimmed: String = st.voice_partial.chars().take(16).collect();
            Some((trimmed, false))
        } else if let Some(ref hint) = st.voice_abstain_hint {
            let trimmed: String = hint.chars().take(18).collect();
            Some((trimmed, true))
        } else if voice_listening {
            Some(("শুনছে...".to_owned(), false))
        } else {
            None
        };
        let ui_font: SharedString = st.draft.ui_font.clone().into();
        let confirm_exit = st.draft.confirm_on_exit;
        let close_action = st.draft.close_action;
        let shader = st.shader_surface.clone();
        let ui_phase = st.ui_phase;
        let inactive_alpha = f32::from(st.draft.top_bar_opacity_pct) / 100.0;
        let alpha = if !st.draft.fade_when_inactive || self.hovered || window.is_window_active() {
            0.98
        } else {
            inactive_alpha
        };

        let next_layout = match active_layout {
            LayoutKind::Phonetic => LayoutKind::Probhat,
            LayoutKind::Probhat => LayoutKind::Jatiya,
            LayoutKind::Jatiya => LayoutKind::Phonetic,
        };

        let st_mode = self.state.clone();
        let st_voice = self.state.clone();
        let st_cycle = self.state.clone();
        let st_viewer = self.state.clone();
        let st_mouse = self.state.clone();
        let st_settings = self.state.clone();
        let st_close = self.state.clone();

        let shader_glow = if voice_listening {
            (0.90 + voice_rms * 0.8).min(1.0)
        } else {
            0.85
        };
        let voice_pulse = if voice_listening {
            voice_rms.clamp(0.2, 1.0)
        } else if bangla {
            0.45
        } else {
            0.15
        };
        let shadow = shader
            .as_ref()
            .and_then(|s| s.shadow_layer(&palette, bangla || voice_listening).ok());
        let blur = shader.as_ref().map(|s| s.backdrop_blur());

        painted()
            .size_full()
            .rounded_full()
            .border_1()
            .border_color(palette.border_strong)
            .when_some(shadow, |el, sh| el.shadow_paint(sh))
            .when_some(blur, |el, b| el.backdrop_blur(b))
            .bg_paint(make_gpu_paint_dynamic(
                shader.as_ref(),
                &palette,
                if voice_listening {
                    [0.50, 0.50]
                } else if bangla {
                    [0.22, 0.5]
                } else {
                    [0.78, 0.5]
                },
                shader_glow,
                22.0,
                Some(alpha),
                ui_phase,
                voice_pulse,
            ))
            .child(
                div()
                    .id("shadhin-top-bar")
                    .size_full()
                    .min_w_0()
                    .overflow_hidden()
                    .px_2p5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        this.hovered = *hovered;
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.start_window_move();
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py_1()
                                    .rounded_full()
                                    .bg(palette.bg_elevated)
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(palette.accent)
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(shadhin_svg_logo(18.0))
                                    .child("Shadhin"),
                            )
                            .child(
                                div()
                                    .font_family(ui_font.clone())
                                    .child(action_button(
                                        "tb-mode-toggle",
                                        if bangla { "বাংলা Mode" } else { "English Mode" },
                                        bangla,
                                        &palette,
                                        move |_, _, cx| st_mode.update(cx, |s, cx| s.toggle_mode(cx)),
                                    )),
                            )
                            .child(action_button(
                                "tb-layout-cycle",
                                active_layout.display_name(),
                                false,
                                &palette,
                                move |_, _, cx| {
                                    st_cycle.update(cx, |s, cx| s.set_layout_immediate(next_layout, cx))
                                },
                            ))
                            .child(action_button(
                                "tb-voice-toggle",
                                if voice_listening { "Listening" } else { "Mic" },
                                voice_listening,
                                &palette,
                                move |_, _, cx| {
                                    st_voice.update(cx, |s, cx| s.toggle_voice_listening(cx))
                                },
                            ))
                            .when_some(voice_pill, |el, (pill_text, is_warn)| {
                                el.child(
                                    div()
                                        .max_w(px(110.))
                                        .overflow_hidden()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(palette.bg_elevated)
                                        .border_1()
                                        .border_color(if is_warn { palette.warning } else { palette.success })
                                        .font_family(ui_font.clone())
                                        .text_xs()
                                        .text_color(if is_warn { palette.warning } else { palette.text_primary })
                                        .child(pill_text),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(action_button(
                                "tb-layout-viewer",
                                "Layout",
                                false,
                                &palette,
                                move |_, _, cx| open_layout_viewer(&st_viewer, false, cx),
                            ))
                            .child(action_button(
                                "tb-avro-mouse",
                                "Mouse",
                                false,
                                &palette,
                                move |_, _, cx| open_layout_viewer(&st_mouse, true, cx),
                            ))
                            .child(action_button(
                                "tb-settings",
                                "Settings",
                                false,
                                &palette,
                                move |_, _, cx| {
                                    open_or_focus_settings(
                                        &st_settings,
                                        Some(SettingsTab::General),
                                        cx,
                                    )
                                },
                            ))
                    .child(if self.confirming_exit {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.warning)
                                    .child("Exit?"),
                            )
                            .child(action_button(
                                "tb-confirm-exit-yes",
                                "Yes",
                                true,
                                &palette,
                                move |_, _, cx| cx.quit(),
                            ))
                            .child(action_button(
                                "tb-confirm-exit-no",
                                "No",
                                false,
                                &palette,
                                cx.listener(|this, _, _, cx| {
                                    this.confirming_exit = false;
                                    cx.notify();
                                }),
                            ))
                    } else {
                        div().child(action_button(
                            "tb-jump-tray",
                            if close_action == CloseAction::Exit { "Exit" } else { "Tray" },
                            false,
                            &palette,
                            cx.listener(move |this, _, window, cx| {
                                if close_action == CloseAction::Exit {
                                    if confirm_exit {
                                        this.confirming_exit = true;
                                        cx.notify();
                                    } else {
                                        cx.quit();
                                    }
                                } else {
                                    window.remove_window();
                                    st_close.update(cx, |s, cx| {
                                        s.top_bar_window = None;
                                        s.top_bar_visible = false;
                                        s.sync_tray();
                                        cx.notify();
                                    });
                                }
                            }),
                        ))
                    }),
                    ),
            )
    }
}
