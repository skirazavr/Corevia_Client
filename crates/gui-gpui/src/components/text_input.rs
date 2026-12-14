//! Reusable interactive `TextInput` entity for GPUI with UTF-8 editing, cursor
//! navigation, select-all, clipboard copy/paste, and password reveal toggle.

use crate::theme::Palette;
use corevia_core::i18n;
use gpui::{
    div, prelude::FluentBuilder, px, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(#[allow(dead_code)] String),
    Submit,
    Tab,
}

pub struct TextInput {
    value: String,
    cursor: usize,
    selected_all: bool,
    placeholder_key: &'static str,
    secure: bool,
    reveal: bool,
    focus_handle: FocusHandle,
    palette: Palette,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(
        placeholder_key: &'static str,
        initial: impl Into<String>,
        secure: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = initial.into();
        let cursor = value.chars().count();
        Self {
            value,
            cursor,
            selected_all: false,
            placeholder_key,
            secure,
            reveal: false,
            focus_handle: cx.focus_handle(),
            palette,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(idx, _)| idx)
            .unwrap_or(self.value.len())
    }

    fn insert_str(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.selected_all {
            self.value.clear();
            self.cursor = 0;
            self.selected_all = false;
        }
        let byte_idx = self.char_to_byte(self.cursor);
        self.value.insert_str(byte_idx, text);
        self.cursor += text.chars().count();
        cx.emit(TextInputEvent::Changed(self.value.clone()));
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd = mods.control || mods.platform;

        match key {
            "enter" => {
                cx.emit(TextInputEvent::Submit);
                return;
            }
            "tab" => {
                cx.emit(TextInputEvent::Tab);
                return;
            }
            "backspace" => {
                if self.selected_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.selected_all = false;
                } else if self.cursor > 0 {
                    let end = self.char_to_byte(self.cursor);
                    let start = self.char_to_byte(self.cursor - 1);
                    self.value.replace_range(start..end, "");
                    self.cursor -= 1;
                }
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
                return;
            }
            "delete" => {
                if self.selected_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.selected_all = false;
                } else {
                    let len = self.value.chars().count();
                    if self.cursor < len {
                        let start = self.char_to_byte(self.cursor);
                        let end = self.char_to_byte(self.cursor + 1);
                        self.value.replace_range(start..end, "");
                    }
                }
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
                return;
            }
            "left" => {
                self.selected_all = false;
                self.cursor = self.cursor.saturating_sub(1);
                cx.notify();
                return;
            }
            "right" => {
                self.selected_all = false;
                let len = self.value.chars().count();
                if self.cursor < len {
                    self.cursor += 1;
                }
                cx.notify();
                return;
            }
            "home" => {
                self.selected_all = false;
                self.cursor = 0;
                cx.notify();
                return;
            }
            "end" => {
                self.selected_all = false;
                self.cursor = self.value.chars().count();
                cx.notify();
                return;
            }
            _ => {}
        }

        if cmd {
            match key.to_ascii_lowercase().as_str() {
                "a" => {
                    self.selected_all = !self.value.is_empty();
                    self.cursor = self.value.chars().count();
                    cx.notify();
                }
                "c" => {
                    if !self.secure || self.reveal {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    }
                }
                "v" => {
                    if let Some(clip) = cx.read_from_clipboard()
                        && let Some(text) = clip.text()
                    {
                        let cleaned = text.replace(['\r', '\n'], "");
                        if !cleaned.is_empty() {
                            self.insert_str(&cleaned, cx);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        if !mods.alt
            && let Some(ch) = event.keystroke.key_char.as_deref()
            && !ch.is_empty()
            && !ch.chars().all(|c| c.is_control())
        {
            self.insert_str(ch, cx);
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let p = self.palette;
        let is_empty = self.value.is_empty();

        let display_str: String = if is_empty {
            String::new()
        } else if self.secure && !self.reveal {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        };

        let (before_cursor, after_cursor) = if is_empty {
            (String::new(), String::new())
        } else {
            let chars: Vec<char> = display_str.chars().collect();
            let split = self.cursor.min(chars.len());
            (
                chars[..split].iter().collect(),
                chars[split..].iter().collect(),
            )
        };

        let mut text_row = div()
            .flex_1()
            .overflow_hidden()
            .flex()
            .items_center()
            .text_sm();

        if is_empty {
            let placeholder: SharedString = i18n::t(self.placeholder_key).to_string().into();
            text_row = text_row.child(
                div()
                    .text_color(p.text_muted())
                    .child(placeholder),
            );
            if focused {
                text_row = text_row.child(div().w(px(1.5)).h(px(16.0)).bg(p.accent()));
            }
        } else {
            let fg = if self.selected_all {
                p.accent_text()
            } else {
                p.text_primary()
            };
            let bg_sel = if self.selected_all {
                p.accent_soft()
            } else {
                p.bg_input()
            };
            text_row = text_row
                .child(
                    div()
                        .bg(bg_sel)
                        .text_color(fg)
                        .child(SharedString::from(before_cursor)),
                )
                .when_some(
                    focused.then_some(()),
                    |el, _| el.child(div().w(px(1.5)).h(px(16.0)).bg(p.accent())),
                )
                .child(
                    div()
                        .bg(bg_sel)
                        .text_color(fg)
                        .child(SharedString::from(after_cursor)),
                );
        }

        let mut root = div()
            .id(SharedString::from(format!("input-{}", self.placeholder_key)))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus_handle.focus(window, cx);
            }))
            .h(px(46.0))
            .px_3()
            .rounded_lg()
            .bg(p.bg_input())
            .border_1()
            .border_color(if focused { p.accent() } else { p.border_strong() })
            .flex()
            .items_center()
            .gap_2()
            .cursor_text()
            .child(text_row);

        if self.secure {
            let eye_label: SharedString = if self.reveal { "Hide" } else { "Show" }.into();
            root = root.child(
                div()
                    .id(SharedString::from(format!(
                        "input-eye-{}",
                        self.placeholder_key
                    )))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(p.bg_surface2())
                    .text_xs()
                    .text_color(p.text_secondary())
                    .cursor_pointer()
                    .child(eye_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reveal = !this.reveal;
                        cx.notify();
                    })),
            );
        }

        root
    }
}
