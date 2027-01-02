use bangla_core::{CloseAction, LayoutKind};
use gpui::popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions};
use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Entity, MouseButton, Pixels, Point, SharedString,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
    div, point, prelude::*, px, size, svg,
};
use xgpui_shader::painted;

use crate::app_state::{
    AppState, SettingsTab, dismiss_top_bar_tooltip, open_emoji_picker, open_layout_viewer,
    open_or_focus_settings, toggle_virtual_keypad,
};
use crate::ui_widgets::shadhin_svg_logo;
use crate::utility_window::start_floating_window_move;
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;
use bangla_gui_support::theme::ThemePalette;

const ICON_GRIP_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 20" fill="currentColor"><circle cx="3.5" cy="4.5" r="1.35"/><circle cx="8.5" cy="4.5" r="1.35"/><circle cx="3.5" cy="10" r="1.35"/><circle cx="8.5" cy="10" r="1.35"/><circle cx="3.5" cy="15.5" r="1.35"/><circle cx="8.5" cy="15.5" r="1.35"/></svg>"#;

const ICON_LANG_BANGLA_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h10"/><path d="M9 6c0 4-3 7-5 8"/><path d="M8.5 11.5c1.5 1.8 3.2 2.8 5.2 2.8"/><path d="M13 18l3.2-7.5L19.5 18"/><path d="M14.1 15.8h4.2"/></svg>"#;

const ICON_LANG_EN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8"/><path d="M3.6 15h16.8"/><path d="M12 3a13 13 0 0 1 0 18"/><path d="M12 3a13 13 0 0 0 0 18"/></svg>"#;

const ICON_NUMERAL_BN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 6.2C4.5 9.5 10.2 10 10.2 14.2C10.2 16.8 8.5 18.2 6.6 18C5.1 17.8 5.1 15.6 6.7 15.6C8.2 15.6 8.2 17.8 6.6 18"/><path d="M14.2 6.2C12.6 6.8 13.2 9.2 15.6 9.2C18.2 9.2 19.4 10.4 19.2 12.2C19 14 16.8 14.5 13.2 14.5C15.4 14.8 17.8 16.1 19.8 18"/></svg>"#;

const ICON_NUMERAL_EN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.8 8.8C6.1 7.7 7.1 6.8 7.8 6.2V17.5"/><path d="M5 17.5H10.4"/><path d="M12.8 9.2C13 7.2 14.5 6.2 16.4 6.2C18.3 6.2 19.6 7.4 19.6 9.2C19.6 11.2 17.8 12.6 12.8 17.5H19.8"/></svg>"#;

const ICON_LAYOUT_PHONETIC_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l1.9 4.6L18.5 9.5l-4.6 1.9L12 16l-1.9-4.6L5.5 9.5l4.6-1.9Z"/><path d="M19 16l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8Z"/></svg>"#;

const ICON_LAYOUT_SYLHETI_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16"/><path d="M7 7v5c0 4 2.5 6 5 6s5-2 5-6V7"/><path d="M9.5 11.5h5"/></svg>"#;

const ICON_LAYOUT_PROBHAT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 3v2"/><path d="M12 19v2"/><path d="M5.6 5.6l1.4 1.4"/><path d="M17 17l1.4 1.4"/><path d="M3 12h2"/><path d="M19 12h2"/><path d="M5.6 18.4L7 17"/><path d="M17 7l1.4-1.4"/></svg>"#;

const ICON_LAYOUT_JATIYA_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5"/></svg>"#;

const ICON_MIC_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="3" width="6" height="10" rx="3"/><path d="M5 10a7 7 0 0 0 14 0"/><path d="M12 17v4"/><path d="M8.5 21h7"/></svg>"#;

const ICON_KEYBOARD_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="5" width="19" height="14" rx="2.5"/><path d="M6.5 9.5h.01"/><path d="M10 9.5h.01"/><path d="M14 9.5h.01"/><path d="M17.5 9.5h.01"/><path d="M6.5 13h.01"/><path d="M17.5 13h.01"/><path d="M8 15.5h8"/></svg>"#;

const ICON_TOUCH_PAD_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 4l6.5 15.5 2.4-5.4 5.4-2.4Z"/><path d="M15 4.5a5 5 0 0 1 4.5 4.5"/></svg>"#;

const ICON_EMOJI_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M8 14s1.5 2 4 2 4-2 4-2"/><path d="M9 9h.01"/><path d="M15 9h.01"/></svg>"#;

const ICON_SETTINGS_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h8"/><path d="M16 7h4"/><circle cx="14" cy="7" r="2"/><path d="M4 17h4"/><path d="M12 17h8"/><circle cx="10" cy="17" r="2"/><path d="M4 12h11"/><circle cx="17" cy="12" r="2"/></svg>"#;

const ICON_TRAY_HIDE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v10"/><path d="M8.5 10.5L12 14l3.5-3.5"/><path d="M4 16v2.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V16"/></svg>"#;

const ICON_EXIT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.3 6.6a8 8 0 1 1-12.6 0"/><path d="M12 3v8"/></svg>"#;

const ICON_CHECK_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13l4 4L19 7"/></svg>"#;

const ICON_CLOSE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12"/><path d="M18 6L6 18"/></svg>"#;

#[derive(Clone, Debug)]
struct TooltipSpec {
    id: &'static str,
    title: SharedString,
    shortcut: &'static str,
    anchor_x: f32,
    anchor_w: f32,
}

impl TooltipSpec {
    fn estimated_size(&self) -> (f32, f32) {
        let chars = self.title.chars().count() as f32;
        let shortcut_w = if self.shortcut.is_empty() {
            0.0
        } else {
            self.shortcut.len() as f32 * 6.5 + 16.0
        };
        let w = (chars * 6.8 + shortcut_w + 26.0).clamp(112.0, 260.0);
        (w, 30.0)
    }
}

/// Non-activating translucent pill tooltip window anchored under hovered Top Bar icons.
pub struct TopBarTooltipWindow {
    state: Entity<AppState>,
    title: SharedString,
    shortcut: &'static str,
}

impl TopBarTooltipWindow {
    fn new(state: Entity<AppState>, title: SharedString, shortcut: &'static str) -> Self {
        Self {
            state,
            title,
            shortcut,
        }
    }
}

impl gpui::Render for TopBarTooltipWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.state.read(cx);
        let palette = st.palette();
        let ui_font: SharedString = st.draft.ui_font.clone().into();
        let has_shortcut = !self.shortcut.is_empty();

        div()
            .size_full()
            .p(px(2.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .h(px(26.))
                    .px_2p5()
                    .rounded_lg()
                    .bg(palette.bg_surface)
                    .border_1()
                    .border_color(palette.border_strong)
                    .font_family(ui_font)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .child(self.title.clone()),
                    )
                    .when(has_shortcut, |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_sm()
                                .bg(palette.bg_elevated)
                                .border_1()
                                .border_color(palette.border)
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.accent)
                                .child(self.shortcut),
                        )
                    }),
            )
    }
}

pub const TOP_BAR_WIDTH_PX: f32 = 382.0;
pub const TOP_BAR_CONFIRM_WIDTH_PX: f32 = 412.0;
pub const TOP_BAR_HEIGHT_PX: f32 = 44.0;

/// Floating icon-only Shadhin capsule dock featuring full-color `shadhin.svg` emblem,
/// drag-anywhere glass handle, live WGSL stadium border & glow, and hover tooltips.
pub struct TopBarWindow {
    state: Entity<AppState>,
    hovered: bool,
    hovered_slot: Option<&'static str>,
    confirming_exit: bool,
    hover_glow: [f32; 2],
    press_slot: Option<(&'static str, Point<Pixels>)>,
    suppress_next_click: bool,
}

impl TopBarWindow {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            let b = window.bounds();
            let x = f32::from(b.origin.x).round() as i32;
            let y = f32::from(b.origin.y).round() as i32;
            if x > 0 || y > 0 {
                this.state
                    .update(cx, |st, _| st.record_top_bar_position(x, y));
            }
        })
        .detach();
        Self {
            state,
            hovered: false,
            hovered_slot: None,
            confirming_exit: false,
            hover_glow: [0.35, 0.50],
            press_slot: None,
            suppress_next_click: false,
        }
    }

    fn show_tooltip(&mut self, spec: TooltipSpec, window: &mut Window, cx: &mut Context<Self>) {
        if self.hovered_slot == Some(spec.id) {
            return;
        }
        self.hovered_slot = Some(spec.id);
        let center_norm = ((spec.anchor_x + spec.anchor_w * 0.5) / 422.0).clamp(0.08, 0.92);
        self.hover_glow = [center_norm, 0.50];

        let state_ref = self.state.clone();
        let (tip_w, tip_h) = spec.estimated_size();
        let parent_handle = window.window_handle();
        let anchor_rect = Bounds::new(
            point(px(spec.anchor_x), px(6.)),
            size(px(spec.anchor_w), px(44.)),
        );
        let parent_bounds = window.bounds();
        let parent_origin = parent_bounds.origin;
        let mut tip_x =
            f32::from(parent_origin.x) + spec.anchor_x + spec.anchor_w * 0.5 - tip_w * 0.5;
        let mut tip_y = f32::from(parent_origin.y) + 54.0;
        if let Some(display) = window.display(cx) {
            let db = display.bounds();
            let min_x = f32::from(db.origin.x) + 6.0;
            let max_x = f32::from(db.origin.x + db.size.width) - tip_w - 6.0;
            let max_y = f32::from(db.origin.y + db.size.height) - tip_h - 6.0;
            tip_x = tip_x.clamp(min_x, max_x.max(min_x));
            if tip_y > max_y {
                tip_y =
                    (f32::from(parent_origin.y) - tip_h - 2.0).max(f32::from(db.origin.y) + 4.0);
            }
        }
        let fallback_origin = point(px(tip_x), px(tip_y));
        let tip_size = size(px(tip_w), px(tip_h));
        let title = spec.title;
        let shortcut = spec.shortcut;
        let app_id = Some(crate::utility_window::OVERLAY_APP_ID.to_owned());

        let old_tip = state_ref.update(cx, |st, _| st.top_bar_tooltip_window.take());
        if let Some(old) = old_tip {
            let _ = old.update(cx, |_, w, _| w.remove_window());
        }

        let anchored_opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                tip_size,
            ))),
            kind: WindowKind::AnchoredPopup(PopupOptions {
                parent: parent_handle,
                anchor_rect,
                anchor: PopupAnchor::Bottom,
                gravity: PopupGravity::Bottom,
                constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
                    | PopupConstraintAdjustment::FLIP_Y,
                offset: point(px(0.), px(2.)),
                grab: false,
            }),
            app_id: app_id.clone(),
            titlebar: None,
            focus: false,
            show: true,
            is_movable: false,
            is_resizable: false,
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        let st_for_tip = state_ref.clone();
        let opened = cx
            .open_window(anchored_opts, |_, cx| {
                cx.new(|_| TopBarTooltipWindow::new(st_for_tip.clone(), title.clone(), shortcut))
            })
            .or_else(|_| {
                let popup_opts = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        fallback_origin,
                        tip_size,
                    ))),
                    kind: WindowKind::PopUp,
                    app_id,
                    titlebar: None,
                    focus: false,
                    show: true,
                    is_movable: false,
                    is_resizable: false,
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Transparent,
                    ..Default::default()
                };
                let st_fallback = state_ref.clone();
                cx.open_window(popup_opts, |_, cx| {
                    cx.new(|_| {
                        TopBarTooltipWindow::new(st_fallback.clone(), title.clone(), shortcut)
                    })
                })
            });

        if let Ok(handle) = opened {
            state_ref.update(cx, |st, _| {
                st.top_bar_tooltip_window = Some(handle);
            });
        }
        cx.notify();
    }

    fn hide_tooltip_if(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.hovered_slot == Some(id) {
            self.hovered_slot = None;
            dismiss_top_bar_tooltip(&self.state, cx);
            cx.notify();
        }
    }

    fn clear_all_tooltips(&mut self, cx: &mut Context<Self>) {
        self.hovered_slot = None;
        dismiss_top_bar_tooltip(&self.state, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dock_icon(
        &self,
        spec: TooltipSpec,
        icon_bytes: &'static [u8],
        active: bool,
        dot_color: Option<gpui::Rgba>,
        warning_tint: bool,
        palette: &ThemePalette,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let slot_id = spec.id;
        let is_hovered = self.hovered_slot == Some(slot_id);
        let bg = if active {
            if warning_tint {
                palette.warning
            } else {
                palette.accent
            }
        } else if is_hovered {
            palette.bg_keycap_hover
        } else {
            gpui::rgba(0x00000000)
        };
        let fg = if active {
            palette.text_on_accent
        } else if warning_tint {
            palette.warning
        } else if is_hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        let border_col = if active {
            if warning_tint {
                palette.warning
            } else {
                palette.accent
            }
        } else if is_hovered {
            palette.border_strong
        } else {
            gpui::rgba(0x00000000)
        };

        let hover_spec = spec.clone();
        div()
            .id(slot_id)
            .relative()
            .w(px(28.))
            .h(px(28.))
            .flex_shrink_0()
            .rounded_full()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .bg(bg)
            .border_1()
            .border_color(border_col)
            .on_hover(cx.listener(move |this, entered, window, cx| {
                if *entered {
                    this.show_tooltip(hover_spec.clone(), window, cx);
                } else {
                    this.hide_tooltip_if(slot_id, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    this.press_slot = Some((slot_id, ev.position));
                    this.suppress_next_click = false;
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, ev: &gpui::MouseMoveEvent, window, cx| {
                    if ev.pressed_button == Some(MouseButton::Left)
                        && let Some((pressed_id, start)) = this.press_slot
                        && pressed_id == slot_id
                    {
                        let delta =
                            (ev.position.x - start.x).abs() + (ev.position.y - start.y).abs();
                        if delta >= px(5.) {
                            this.press_slot = None;
                            this.suppress_next_click = true;
                            this.clear_all_tooltips(cx);
                            start_floating_window_move(window);
                        }
                    }
                }),
            )
            .on_click(cx.listener(move |this, ev, window, cx| {
                this.press_slot = None;
                if this.suppress_next_click {
                    this.suppress_next_click = false;
                    return;
                }
                this.clear_all_tooltips(cx);
                on_click(ev, window, cx);
            }))
            .child(svg().data(icon_bytes).w(px(15.)).h(px(15.)).text_color(fg))
            .when_some(dot_color, |el, col| {
                el.child(
                    div()
                        .absolute()
                        .right(px(2.5))
                        .bottom(px(2.5))
                        .w(px(5.))
                        .h(px(5.))
                        .rounded_full()
                        .bg(col)
                        .border_1()
                        .border_color(palette.bg_window),
                )
            })
    }
}

fn render_divider(palette: &ThemePalette) -> AnyElement {
    div()
        .w(px(1.))
        .h(px(15.))
        .mx(px(2.))
        .flex_shrink_0()
        .bg(palette.border)
        .into_any_element()
}

impl gpui::Render for TopBarWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.state.read(cx);
        let palette = st.palette();
        let bangla = st.bangla_mode;
        let active_layout = st.draft.layout;
        let voice_listening = st.voice_listening;
        let voice_rms = st.voice_rms;
        let avro_mouse = st.avro_mouse_mode;
        let confirm_exit = st.draft.confirm_on_exit;
        let close_action = st.draft.close_action;
        let shader = st.shader_surface.clone();
        let ui_phase = st.ui_phase;
        let inactive_alpha = f32::from(st.draft.top_bar_opacity_pct) / 100.0;
        let alpha = if !st.draft.fade_when_inactive || self.hovered || window.is_window_active() {
            0.96
        } else {
            inactive_alpha
        };

        let mut cycle = Vec::with_capacity(4);
        if st.draft.enabled_phonetic {
            cycle.push(LayoutKind::Phonetic);
        }
        if st.draft.enabled_sylheti_phonetic {
            cycle.push(LayoutKind::SylhetiPhonetic);
        }
        if st.draft.enabled_probhat {
            cycle.push(LayoutKind::Probhat);
        }
        if st.draft.enabled_jatiya {
            cycle.push(LayoutKind::Jatiya);
        }
        let next_layout = if cycle.is_empty() {
            LayoutKind::Phonetic
        } else if let Some(pos) = cycle.iter().position(|&l| l == active_layout) {
            cycle[(pos + 1) % cycle.len()]
        } else {
            cycle[0]
        };
        let (layout_icon, layout_label, layout_dot) = match active_layout {
            LayoutKind::Phonetic => (
                ICON_LAYOUT_PHONETIC_SVG,
                "Layout: Avro Phonetic",
                Some(palette.accent),
            ),
            LayoutKind::SylhetiPhonetic => (
                ICON_LAYOUT_SYLHETI_SVG,
                "Layout: Sylheti Phonetic (SYL)",
                Some(palette.success),
            ),
            LayoutKind::Probhat => (
                ICON_LAYOUT_PROBHAT_SVG,
                "Layout: Probhat",
                Some(palette.accent_secondary),
            ),
            LayoutKind::Jatiya => (
                ICON_LAYOUT_JATIYA_SVG,
                "Layout: Jatiya",
                Some(palette.warning),
            ),
            other => (
                ICON_LAYOUT_JATIYA_SVG,
                other.display_name(),
                Some(palette.accent_secondary),
            ),
        };
        let voice_title: SharedString = if !st.voice_partial.is_empty() {
            let total = st.voice_partial.chars().count();
            let snippet = if total > 30 {
                let tail: String = st.voice_partial.chars().skip(total - 30).collect();
                format!("…{tail}")
            } else {
                st.voice_partial.clone()
            };
            format!("Listening: {snippet}").into()
        } else if let Some(ref hint) = st.voice_abstain_hint {
            let trimmed: String = hint.chars().take(24).collect();
            trimmed.into()
        } else if voice_listening {
            "Voice Listening... Click to Stop".into()
        } else {
            "Voice Dictation".into()
        };

        let emoji_shortcut = st.draft.emoji_picker_hotkey.as_str();
        let shader_glow = if voice_listening {
            (0.92 + voice_rms * 0.8).min(1.0)
        } else if self.hovered {
            0.95
        } else {
            0.78
        };
        let voice_pulse = if voice_listening {
            voice_rms.clamp(0.28, 1.0)
        } else if bangla {
            0.42
        } else {
            0.14
        };
        let shadow = shader
            .as_ref()
            .and_then(|s| s.shadow_layer(&palette, bangla || voice_listening).ok());
        let border_layer = shader
            .as_ref()
            .and_then(|s| s.border_layer(&palette, ui_phase).ok());
        let blur = shader.as_ref().map(|s| s.backdrop_blur());

        let st_mode = self.state.clone();
        let st_numeral = self.state.clone();
        let st_cycle = self.state.clone();
        let is_ascii_num = st.draft.numeral_mode == bangla_core::NumeralMode::Ascii;
        let (settings_title, settings_dot): (SharedString, Option<gpui::Rgba>) =
            match &st.update_state {
                crate::self_update::UpdateState::ReadyToRestart { update, .. } => (
                    format!("Shadhin Settings — Update v{} Ready", update.version).into(),
                    Some(palette.success),
                ),
                crate::self_update::UpdateState::Available(update) => (
                    format!("Shadhin Settings — Update v{} Available", update.version).into(),
                    Some(palette.accent),
                ),
                _ => ("Shadhin Settings".into(), None),
            };
        let numeral_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-numeral-toggle",
                title: if is_ascii_num {
                    "Numerals: 0-9 (Click for ০-৯)".into()
                } else {
                    "Numerals: ০-৯ (Click for 0-9)".into()
                },
                shortcut: "",
                anchor_x: 121.0,
                anchor_w: 28.0,
            },
            if is_ascii_num {
                ICON_NUMERAL_EN_SVG
            } else {
                ICON_NUMERAL_BN_SVG
            },
            false,
            if is_ascii_num {
                Some(palette.accent)
            } else {
                Some(palette.warning)
            },
            false,
            &palette,
            move |_, _, cx| st_numeral.update(cx, |s, cx| s.toggle_numeral_mode(cx)),
            cx,
        );
        let st_voice = self.state.clone();
        let st_viewer = self.state.clone();
        let st_mouse = self.state.clone();
        let st_emoji = self.state.clone();
        let st_settings = self.state.clone();
        let st_close = self.state.clone();

        let brand_hovered = self.hovered_slot == Some("tb-brand-drag");

        let mode_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-mode-toggle",
                title: if bangla {
                    "বাংলা Mode Active".into()
                } else {
                    "English Mode (Click for বাংলা)".into()
                },
                shortcut: "F12",
                anchor_x: 61.0,
                anchor_w: 28.0,
            },
            if bangla {
                ICON_LANG_BANGLA_SVG
            } else {
                ICON_LANG_EN_SVG
            },
            bangla,
            Some(if bangla {
                palette.success
            } else {
                palette.accent_secondary
            }),
            false,
            &palette,
            move |_, _, cx| st_mode.update(cx, |s, cx| s.toggle_mode(cx)),
            cx,
        );

        let layout_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-layout-cycle",
                title: layout_label.into(),
                shortcut: "Ctrl+Shift+L",
                anchor_x: 91.0,
                anchor_w: 28.0,
            },
            layout_icon,
            false,
            layout_dot,
            false,
            &palette,
            move |_, _, cx| st_cycle.update(cx, |s, cx| s.set_layout_immediate(next_layout, cx)),
            cx,
        );

        let voice_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-voice-toggle",
                title: voice_title,
                shortcut: "F7",
                anchor_x: 151.0,
                anchor_w: 28.0,
            },
            ICON_MIC_SVG,
            voice_listening,
            if voice_listening {
                Some(palette.success)
            } else {
                None
            },
            false,
            &palette,
            move |_, _, cx| st_voice.update(cx, |s, cx| s.toggle_voice_listening(cx)),
            cx,
        );

        let viewer_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-layout-viewer",
                title: "Keyboard Layout Viewer".into(),
                shortcut: "",
                anchor_x: 181.0,
                anchor_w: 28.0,
            },
            ICON_KEYBOARD_SVG,
            false,
            None,
            false,
            &palette,
            move |_, _, cx| open_layout_viewer(&st_viewer, false, cx),
            cx,
        );

        let mouse_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-avro-mouse",
                title: if avro_mouse {
                    "Virtual Keypad ON (Click to Close)".into()
                } else {
                    "Virtual Keypad (Click to Type)".into()
                },
                shortcut: "",
                anchor_x: 211.0,
                anchor_w: 28.0,
            },
            ICON_TOUCH_PAD_SVG,
            avro_mouse,
            None,
            false,
            &palette,
            move |_, _, cx| toggle_virtual_keypad(&st_mouse, cx),
            cx,
        );

        let emoji_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-emoji-picker",
                title: "Emoji Picker (EN / বাংলা / Banglish)".into(),
                shortcut: emoji_shortcut,
                anchor_x: 241.0,
                anchor_w: 28.0,
            },
            ICON_EMOJI_SVG,
            false,
            None,
            false,
            &palette,
            move |_, _, cx| open_emoji_picker(&st_emoji, cx),
            cx,
        );

        let settings_btn = self.render_dock_icon(
            TooltipSpec {
                id: "tb-settings",
                title: settings_title,
                shortcut: "",
                anchor_x: 271.0,
                anchor_w: 28.0,
            },
            ICON_SETTINGS_SVG,
            false,
            settings_dot,
            false,
            &palette,
            move |_, _, cx| open_or_focus_settings(&st_settings, Some(SettingsTab::General), cx),
            cx,
        );

        let top_view_no = cx.weak_entity();
        let top_view_close = cx.weak_entity();

        let voice_rms_bars: Option<AnyElement> = if voice_listening {
            let amp = voice_rms.clamp(0.08, 1.0);
            let heights = [0.45_f32, 0.85, 1.0, 0.72, 0.50];
            let mut eq = div().flex().items_center().gap(px(2.)).px_1();
            for (i, scale_h) in heights.iter().enumerate() {
                let wave = ((ui_phase * std::f32::consts::TAU + i as f32 * 1.15).sin() * 0.5 + 0.5)
                    * 0.65
                    + 0.35;
                let h_px = (5.0 + 13.0 * amp * scale_h * wave).clamp(5.0, 18.0);
                eq = eq.child(
                    div()
                        .w(px(2.5))
                        .h(px(h_px))
                        .rounded_full()
                        .bg(palette.success),
                );
            }
            Some(eq.into_any_element())
        } else {
            None
        };
        let st_pill_mode = self.state.clone();
        let voice_context_pill: Option<AnyElement> = if !voice_listening {
            let (badge, dot) = if !bangla {
                ("EN", palette.text_secondary)
            } else if active_layout == LayoutKind::SylhetiPhonetic {
                ("ꠍꠤ", palette.accent_secondary)
            } else {
                ("বা", palette.success)
            };
            Some(
                div()
                    .id("tb-context-pill")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .py_0p5()
                    .rounded_full()
                    .bg(palette.bg_elevated)
                    .border_1()
                    .border_color(gpui::rgba(0x00000000))
                    .hover(|s| s.border_color(palette.accent))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| st_pill_mode.update(cx, |s, cx| s.toggle_mode(cx)))
                    .child(div().w(px(5.)).h(px(5.)).rounded_full().bg(dot))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(badge),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };
        let tail_controls = if self.confirming_exit {
            let yes_btn = self.render_dock_icon(
                TooltipSpec {
                    id: "tb-confirm-exit-yes",
                    title: "Confirm Exit Shadhin".into(),
                    shortcut: "",
                    anchor_x: 310.0,
                    anchor_w: 28.0,
                },
                ICON_CHECK_SVG,
                true,
                None,
                true,
                &palette,
                move |_, _, cx| cx.quit(),
                cx,
            );
            let no_btn = self.render_dock_icon(
                TooltipSpec {
                    id: "tb-confirm-exit-no",
                    title: "Cancel".into(),
                    shortcut: "",
                    anchor_x: 340.0,
                    anchor_w: 28.0,
                },
                ICON_CLOSE_SVG,
                false,
                None,
                false,
                &palette,
                move |_, window, cx| {
                    window.resize(size(px(TOP_BAR_WIDTH_PX), px(TOP_BAR_HEIGHT_PX)));
                    let view = top_view_no.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.confirming_exit = false;
                            cx.notify();
                        });
                    });
                },
                cx,
            );
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(yes_btn)
                .child(no_btn)
                .into_any_element()
        } else {
            let close_btn = self.render_dock_icon(
                TooltipSpec {
                    id: "tb-jump-tray",
                    title: if close_action == CloseAction::Exit {
                        "Exit Shadhin".into()
                    } else {
                        "Hide to System Tray".into()
                    },
                    shortcut: "",
                    anchor_x: 310.0,
                    anchor_w: 28.0,
                },
                if close_action == CloseAction::Exit {
                    ICON_EXIT_SVG
                } else {
                    ICON_TRAY_HIDE_SVG
                },
                false,
                None,
                close_action == CloseAction::Exit,
                &palette,
                move |_, window, cx| {
                    if close_action == CloseAction::Exit {
                        if confirm_exit {
                            window
                                .resize(size(px(TOP_BAR_CONFIRM_WIDTH_PX), px(TOP_BAR_HEIGHT_PX)));
                            let view = top_view_close.clone();
                            cx.defer(move |cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.confirming_exit = true;
                                    cx.notify();
                                });
                            });
                        } else {
                            cx.quit();
                        }
                    } else {
                        let st = st_close.clone();
                        cx.defer(move |cx| {
                            crate::app_state::hide_top_bar_window(&st, cx);
                        });
                    }
                },
                cx,
            );
            close_btn.into_any_element()
        };

        div()
            .id("top-bar-outer")
            .size_full()
            .p(px(4.))
            .on_hover(cx.listener(|this, entered, _, cx| {
                this.hovered = *entered;
                if !*entered {
                    this.clear_all_tooltips(cx);
                }
                cx.notify();
            }))
            .child(
                painted()
                    .w_full()
                    .h_full()
                    .rounded_full()
                    .border_1()
                    .border_color(palette.border_strong)
                    .when_some(shadow, |el, sh| el.shadow_paint(sh))
                    .when_some(border_layer, |el, border| el.animated_border(border))
                    .when_some(blur, |el, b| el.backdrop_blur(b))
                    .bg_paint(make_gpu_paint_dynamic(
                        shader.as_ref(),
                        &palette,
                        self.hover_glow,
                        shader_glow,
                        18.0,
                        Some(alpha),
                        ui_phase,
                        voice_pulse,
                    ))
                    .child(
                        div()
                            .id("shadhin-top-bar")
                            .size_full()
                            .px(px(8.))
                            .rounded_full()
                            .cursor_grab()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.clear_all_tooltips(cx);
                                    cx.stop_propagation();
                                    start_floating_window_move(window);
                                }),
                            )
                            .child(
                                div()
                                    .id("tb-brand-drag")
                                    .window_control_area(gpui::WindowControlArea::Drag)
                                    .w(px(38.))
                                    .h(px(28.))
                                    .px(px(4.))
                                    .rounded_full()
                                    .cursor_grab()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(4.))
                                    .bg(if brand_hovered {
                                        palette.bg_elevated
                                    } else {
                                        gpui::rgba(0x00000000)
                                    })
                                    .on_hover(cx.listener(|this, entered, window, cx| {
                                        if *entered {
                                            this.show_tooltip(
                                                TooltipSpec {
                                                    id: "tb-brand-drag",
                                                    title: "Shadhin · Drag to Move".into(),
                                                    shortcut: "",
                                                    anchor_x: 12.0,
                                                    anchor_w: 38.0,
                                                },
                                                window,
                                                cx,
                                            );
                                        } else {
                                            this.hide_tooltip_if("tb-brand-drag", cx);
                                        }
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.clear_all_tooltips(cx);
                                            cx.stop_propagation();
                                            start_floating_window_move(window);
                                        }),
                                    )
                                    .child(
                                        svg().data(ICON_GRIP_SVG).w(px(8.)).h(px(14.)).text_color(
                                            if brand_hovered {
                                                palette.text_primary
                                            } else {
                                                palette.text_secondary
                                            },
                                        ),
                                    )
                                    .child(shadhin_svg_logo(18.0)),
                            )
                            .child(render_divider(&palette))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.))
                                    .child(mode_btn)
                                    .child(layout_btn)
                                    .child(numeral_btn)
                                    .child(voice_btn)
                                    .when_some(voice_rms_bars, |d, eq| d.child(eq))
                                    .when_some(voice_context_pill, |d, pill| d.child(pill))
                                    .child(viewer_btn)
                                    .child(mouse_btn)
                                    .child(emoji_btn)
                                    .child(settings_btn),
                            )
                            .child(render_divider(&palette))
                            .child(tail_controls),
                    ),
            )
    }
}
