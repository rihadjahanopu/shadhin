use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyDownEvent,
    LayoutId, MouseButton, MouseDownEvent, Pixels, Point, ShapedLine, SharedString, Style, TextRun,
    UTF16Selection, UnderlineStyle, Window, div, fill, point, prelude::*, px, rgba, size,
};

use bangla_gui_support::theme::ThemePalette;

/// Emitted whenever `TextField` text content changes.
#[derive(Debug, Clone)]
pub struct TextChanged(pub String);

/// Reusable single-line GPUI text input supporting OS IME composition, arrow navigation,
/// Backspace/Delete, Home/End, and Ctrl/Cmd+C/V/A.
pub struct TextField {
    focus_handle: FocusHandle,
    content: String,
    placeholder: String,
    selected_range: Range<usize>,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_x: Pixels,
}

impl EventEmitter<TextChanged> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextField {
    pub fn new(
        initial: impl Into<String>,
        placeholder: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: initial.into(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            scroll_x: px(0.),
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.content = text.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.marked_range = None;
        cx.emit(TextChanged(self.content.clone()));
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text(String::new(), cx);
    }

    fn clamp_boundary(&self, idx: usize) -> usize {
        let mut clamped = idx.min(self.content.len());
        while clamped > 0 && !self.content.is_char_boundary(clamped) {
            clamped -= 1;
        }
        clamped
    }

    fn prev_char_boundary(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        self.content[..offset]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        self.content[offset..]
            .chars()
            .next()
            .map(|c| offset + c.len_utf8())
            .unwrap_or(self.content.len())
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let cmd = ks.modifiers.control || ks.modifiers.platform;

        if cmd {
            match ks.key.as_str() {
                "a" => {
                    self.selected_range = 0..self.content.len();
                    cx.notify();
                    return;
                }
                "c" => {
                    let slice = if self.selected_range.is_empty() {
                        self.content.clone()
                    } else {
                        self.content[self.selected_range.clone()].to_owned()
                    };
                    cx.write_to_clipboard(ClipboardItem::new_string(slice));
                    return;
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        self.replace_text_in_range(
                            None,
                            &text.replace(['\r', '\n'], " "),
                            window,
                            cx,
                        );
                    }
                    return;
                }
                _ => {}
            }
        }

        match ks.key.as_str() {
            "backspace" => {
                if self.selected_range.is_empty() {
                    let cur = self.selected_range.end;
                    if cur > 0 {
                        let prev = self.prev_char_boundary(cur);
                        self.selected_range = prev..cur;
                        self.replace_text_in_range(None, "", window, cx);
                    }
                } else {
                    self.replace_text_in_range(None, "", window, cx);
                }
            }
            "delete" => {
                if self.selected_range.is_empty() {
                    let cur = self.selected_range.end;
                    if cur < self.content.len() {
                        let next = self.next_char_boundary(cur);
                        self.selected_range = cur..next;
                        self.replace_text_in_range(None, "", window, cx);
                    }
                } else {
                    self.replace_text_in_range(None, "", window, cx);
                }
            }
            "left" => {
                let prev = self.prev_char_boundary(self.selected_range.start);
                self.selected_range = prev..prev;
                cx.notify();
            }
            "right" => {
                let next = self.next_char_boundary(self.selected_range.end);
                self.selected_range = next..next;
                cx.notify();
            }
            "home" => {
                self.selected_range = 0..0;
                cx.notify();
            }
            "end" => {
                let end = self.content.len();
                self.selected_range = end..end;
                cx.notify();
            }
            _ => {}
        }
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        if let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) {
            let rel_x = ev.position.x - bounds.left() + self.scroll_x;
            let idx = self.clamp_boundary(line.closest_index_for_x(rel_x));
            self.selected_range = idx..idx;
            cx.notify();
        }
    }

    fn utf16_to_utf8(&self, offset_utf16: usize) -> usize {
        utf16_offset_to_utf8(&self.content, offset_utf16)
    }

    fn utf8_to_utf16(&self, offset_utf8: usize) -> usize {
        let clamped = self.clamp_boundary(offset_utf8);
        self.content[..clamped].encode_utf16().count()
    }
}

fn utf16_offset_to_utf8(s: &str, offset_utf16: usize) -> usize {
    let mut utf8 = 0;
    let mut u16_pos = 0;
    for ch in s.chars() {
        if u16_pos >= offset_utf16 {
            break;
        }
        u16_pos += ch.len_utf16();
        utf8 += ch.len_utf8();
    }
    utf8
}

/// Interactive wrapper element attached with `track_focus` so `TextField` receives keys/IME directly.
pub fn render_text_field(
    entity: &Entity<TextField>,
    id: impl Into<ElementId>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let focus_handle = entity.read(cx).focus_handle.clone();
    let is_focused = focus_handle.is_focused(window);
    div()
        .id(id)
        .w_full()
        .h(px(34.))
        .px_2p5()
        .flex()
        .items_center()
        .rounded_md()
        .bg(palette.bg_input)
        .border_1()
        .border_color(if is_focused {
            palette.accent
        } else {
            palette.border
        })
        .track_focus(&focus_handle)
        .cursor(CursorStyle::IBeam)
        .text_sm()
        .text_color(palette.text_primary)
        .on_key_down({
            let entity = entity.clone();
            move |ev, window, cx| {
                entity.update(cx, |this, cx| this.on_key_down(ev, window, cx));
            }
        })
        .on_mouse_down(MouseButton::Left, {
            let entity = entity.clone();
            move |ev, window, cx| {
                entity.update(cx, |this, cx| this.on_mouse_down(ev, window, cx));
            }
        })
        .child(TextFieldCanvas {
            field: entity.clone(),
            palette: *palette,
        })
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let s = self.utf16_to_utf8(range_utf16.start);
        let e = self.utf16_to_utf8(range_utf16.end);
        let (start, end) = if s <= e { (s, e) } else { (e, s) };
        actual_range.replace(self.utf8_to_utf16(start)..self.utf8_to_utf16(end));
        Some(self.content[start..end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf8_to_utf16(self.selected_range.start)
                ..self.utf8_to_utf16(self.selected_range.end),
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|r| self.utf8_to_utf16(r.start)..self.utf8_to_utf16(r.end))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.utf16_to_utf8(r.start)..self.utf16_to_utf8(r.end))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let s = self.clamp_boundary(range.start);
        let e = self.clamp_boundary(range.end);
        let (start, end) = if s <= e { (s, e) } else { (e, s) };
        self.content.replace_range(start..end, new_text);
        let caret = start + new_text.len();
        self.selected_range = caret..caret;
        self.marked_range = None;
        cx.emit(TextChanged(self.content.clone()));
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.utf16_to_utf8(r.start)..self.utf16_to_utf8(r.end))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let s = self.clamp_boundary(range.start);
        let e = self.clamp_boundary(range.end);
        let (start, end) = if s <= e { (s, e) } else { (e, s) };
        self.content.replace_range(start..end, new_text);
        if new_text.is_empty() {
            self.marked_range = None;
            self.selected_range = start..start;
        } else {
            let mark_end = start + new_text.len();
            self.marked_range = Some(start..mark_end);
            self.selected_range = new_selected_range_utf16
                .map(|r| {
                    let s_off = utf16_offset_to_utf8(new_text, r.start);
                    let e_off = utf16_offset_to_utf8(new_text, r.end);
                    let (a, b) = if s_off <= e_off {
                        (s_off, e_off)
                    } else {
                        (e_off, s_off)
                    };
                    (start + a)..(start + b)
                })
                .unwrap_or(mark_end..mark_end);
        }
        cx.emit(TextChanged(self.content.clone()));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.last_layout.as_ref()?;
        let start = self.utf16_to_utf8(range_utf16.start);
        let end = self.utf16_to_utf8(range_utf16.end);
        Some(Bounds::from_corners(
            point(
                bounds.left() + line.x_for_index(start) - self.scroll_x,
                bounds.top(),
            ),
            point(
                bounds.left() + line.x_for_index(end) - self.scroll_x,
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        pt: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line = self.last_layout.as_ref()?;
        let bounds = self.last_bounds.as_ref()?;
        let idx = line.closest_index_for_x(pt.x - bounds.left() + self.scroll_x);
        Some(self.utf8_to_utf16(idx))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }
}

struct TextFieldCanvas {
    field: Entity<TextField>,
    palette: ThemePalette,
}

struct FieldPrepaint {
    line: Option<ShapedLine>,
    cursor: Option<gpui::PaintQuad>,
    selection: Option<gpui::PaintQuad>,
}

impl Element for TextFieldCanvas {
    type RequestLayoutState = ();
    type PrepaintState = FieldPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Self::PrepaintState {
        let (content, placeholder, selected_range, marked_range, scroll_x) = {
            let f = self.field.read(cx);
            (
                f.content.clone(),
                f.placeholder.clone(),
                f.selected_range.clone(),
                f.marked_range.clone(),
                f.scroll_x,
            )
        };
        let style = window.text_style();
        let (display, color): (SharedString, gpui::Hsla) = if content.is_empty() {
            (
                placeholder.into(),
                gpui::Hsla::from(self.palette.text_secondary),
            )
        } else {
            (content.into(), gpui::Hsla::from(self.palette.text_primary))
        };
        let base_run = TextRun {
            len: display.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked) = marked_range {
            vec![
                TextRun {
                    len: marked.start,
                    ..base_run.clone()
                },
                TextRun {
                    len: marked.end.saturating_sub(marked.start),
                    underline: Some(UnderlineStyle {
                        color: Some(base_run.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..base_run.clone()
                },
                TextRun {
                    len: display.len().saturating_sub(marked.end),
                    ..base_run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect()
        } else {
            vec![base_run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display, font_size, &runs, None);
        let cursor_pos = line.x_for_index(selected_range.end);
        let visible_w = (bounds.size.width - px(4.)).max(px(0.));
        let next_scroll = scroll_x
            .min(cursor_pos)
            .max(cursor_pos - visible_w)
            .max(px(0.))
            .min((line.width - visible_w).max(px(0.)));
        self.field.update(cx, |f, _| f.scroll_x = next_scroll);

        let caret_x = bounds.left() + cursor_pos - next_scroll;
        let selection = if !selected_range.is_empty() {
            Some(fill(
                Bounds::from_corners(
                    point(
                        bounds.left() + line.x_for_index(selected_range.start) - next_scroll,
                        bounds.top(),
                    ),
                    point(
                        bounds.left() + line.x_for_index(selected_range.end) - next_scroll,
                        bounds.bottom(),
                    ),
                ),
                rgba(0x3b82f644),
            ))
        } else {
            None
        };
        let cursor = if selected_range.is_empty() {
            Some(fill(
                Bounds::new(
                    point(caret_x, bounds.top() + px(1.)),
                    size(
                        px(1.5),
                        (bounds.bottom() - bounds.top() - px(2.)).max(px(8.)),
                    ),
                ),
                self.palette.accent,
            ))
        } else {
            None
        };

        FieldPrepaint {
            line: Some(line),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let fh = self.field.read(cx).focus_handle.clone();
        let scroll_x = self.field.read(cx).scroll_x;
        window.handle_input(
            &fh,
            ElementInputHandler::new(bounds, self.field.clone()),
            cx,
        );
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if let Some(sel) = prepaint.selection.take() {
                window.paint_quad(sel);
            }
            if let Some(line) = prepaint.line.take() {
                let _ = line.paint(
                    bounds.origin - point(scroll_x, px(0.)),
                    window.line_height(),
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                if fh.is_focused(window)
                    && let Some(cursor) = prepaint.cursor.take()
                {
                    window.paint_quad(cursor);
                }
                self.field.update(cx, |f, _| {
                    f.last_layout = Some(line);
                    f.last_bounds = Some(bounds);
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::utf16_offset_to_utf8;

    #[test]
    fn utf16_offset_to_utf8_respects_bengali_and_surrogate_pairs() {
        let s = "অ😀ব"; // 3 + 4 + 3 = 10 UTF-8 bytes; 1 + 2 + 1 = 4 UTF-16 code units.
        assert_eq!(utf16_offset_to_utf8(s, 0), 0);
        assert_eq!(utf16_offset_to_utf8(s, 1), 3);
        assert_eq!(utf16_offset_to_utf8(s, 3), 7);
        assert_eq!(utf16_offset_to_utf8(s, 4), 10);
        assert_eq!(utf16_offset_to_utf8(s, 99), 10);
    }
}
