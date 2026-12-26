//! Core interactive widgets, custom Iced widget/overlay implementations, and canvas glyphs.
//!
//! Includes:
//! - Primary/default/danger buttons (`action_button`, `ButtonKind`) and `interactive_card`.
//! - Custom `HoverSurface` widget avoiding button-capture overhead on read-only hover cards.
//! - Page scroll wrappers (`page_scroll`, `app_scroll`) with `GaussianScrollEdge` scroll-depth
//!   shadows backed by the lock-free `PAGE_SCROLL_Y` array (`18` entries matching `Page`).
//! - Search input and substring highlighters (`search_box`, `highlighted_text`, `highlighted_chip`).
//! - Custom `AnchoredDropdown` / `DropdownOverlay` widget supporting smart above/below placement,
//!   animated reveal, and click-outside dismissal (`anchored_popup`, `dropdown_menu`).
//! - Modal chrome (`modal_dialog`, `confirm_modal`, `popover_overlay`), form inputs, avatars,
//!   and crisp vector canvas icons (search, chevron, checkmark, close).

use crate::theme::{
    card_shadow, faded, is_light, label, modal_shadow, raw_rgb, rgb, rgba, spaced, FONT, FONT_BOLD,
    FONT_DISPLAY, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::search::split_highlight;
use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{Paragraph as _, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::text::LineHeight;
use iced::widget::{
    button, column, container, image, mouse_area, pin, row, scrollable, space, stack, text,
    text_input,
};
use iced::{
    Animation, Background, Border, Color, ContentFit, Element, Event, Length, Padding, Point,
    Rectangle, Renderer, Shadow, Size, Theme, Vector,
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static HELP_HINTS_ENABLED: AtomicBool = AtomicBool::new(true);

/// Updates the active user's visibility flag for `?` contextual help tooltips.
pub fn set_help_hints_enabled(enabled: bool) {
    HELP_HINTS_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Returns `true` when `?` contextual help tooltips are visible for the signed-in user.
pub fn help_hints_enabled() -> bool {
    HELP_HINTS_ENABLED.load(Ordering::Relaxed)
}

struct HelpQuestionGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for HelpQuestionGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.55)
            .with_line_cap(LineCap::Round);

        // Top hook of '?' centered around (cx, cy)
        let hook = Path::new(|b| {
            b.move_to(Point::new(cx - 2.3, cy - 2.1));
            b.bezier_curve_to(
                Point::new(cx - 2.3, cy - 4.5),
                Point::new(cx + 2.4, cy - 4.5),
                Point::new(cx + 2.4, cy - 1.9),
            );
            b.bezier_curve_to(
                Point::new(cx + 2.4, cy - 0.3),
                Point::new(cx, cy - 0.2),
                Point::new(cx, cy + 1.3),
            );
        });
        frame.stroke(&hook, stroke);

        // Bottom dot of '?'
        let dot = Path::circle(Point::new(cx, cy + 3.7), 0.95);
        frame.fill(&dot, self.color);

        vec![frame.into_geometry()]
    }
}

/// Placement direction for `animated_tooltip` popups relative to their trigger widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimatedTipPosition {
    Bottom,
    Right,
}

/// Visual content and styling specification for a smoothly animated tooltip popup.
#[derive(Debug, Clone)]
pub struct AnimatedTipSpec {
    pub text: String,
    pub badge: Option<(String, Color, Color)>,
    pub max_width: f32,
    pub font: iced::Font,
    pub font_size: f32,
    pub border_color: Color,
    pub bg_color: Color,
    pub pad_x: f32,
    pub pad_y: f32,
    pub radius: f32,
    pub gap: f32,
    pub delay: Duration,
    pub position: AnimatedTipPosition,
    pub alpha: f32,
}

#[derive(Debug, Clone)]
struct AnimatedTipState {
    hovered: bool,
    hover_since: Option<Instant>,
    progress: f32,
    last_tick: Instant,
}

impl Default for AnimatedTipState {
    fn default() -> Self {
        Self {
            hovered: false,
            hover_since: None,
            progress: 0.0,
            last_tick: Instant::now(),
        }
    }
}

struct AnimatedTooltip<'a, M> {
    content: Element<'a, M>,
    spec: AnimatedTipSpec,
}

/// Wraps `content` with a smoothly fading and gliding tooltip overlay.
pub fn animated_tooltip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    spec: AnimatedTipSpec,
) -> Element<'a, M> {
    Element::new(AnimatedTooltip {
        content: content.into(),
        spec,
    })
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for AnimatedTooltip<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<AnimatedTipState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(AnimatedTipState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let st = tree.state.downcast_mut::<AnimatedTipState>();
        let now = Instant::now();
        let is_over = cursor.is_over(layout.bounds());

        if is_over != st.hovered {
            st.hovered = is_over;
            st.hover_since = if is_over { Some(now) } else { None };
            st.last_tick = now;
            shell.request_redraw();
        }

        if let Event::Window(iced::window::Event::RedrawRequested(frame_now)) = event {
            let dt = frame_now
                .saturating_duration_since(st.last_tick)
                .as_secs_f32()
                .min(0.05);
            st.last_tick = *frame_now;

            let ready_to_show = st.hovered
                && st
                    .hover_since
                    .is_some_and(|t| frame_now.saturating_duration_since(t) >= self.spec.delay);

            if ready_to_show {
                if st.progress < 1.0 {
                    st.progress = (st.progress + dt / 0.17).min(1.0);
                    shell.request_redraw();
                }
            } else if st.hovered {
                shell.request_redraw();
            } else if st.progress > 0.0 {
                st.progress = (st.progress - dt / 0.12).max(0.0);
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let progress = tree.state.downcast_ref::<AnimatedTipState>().progress;
        if progress > 0.002 {
            let bounds = layout.bounds();
            let trigger_bounds = Rectangle {
                x: bounds.x + translation.x,
                y: bounds.y + translation.y,
                width: bounds.width,
                height: bounds.height,
            };
            return Some(overlay::Element::new(Box::new(AnimatedTipOverlay {
                spec: self.spec.clone(),
                trigger_bounds,
                progress,
            })));
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

struct AnimatedTipOverlay {
    spec: AnimatedTipSpec,
    trigger_bounds: Rectangle,
    progress: f32,
}

impl<M> overlay::Overlay<M, Theme, Renderer> for AnimatedTipOverlay {
    fn layout(&mut self, _renderer: &Renderer, bounds: Size) -> layout::Node {
        let eased = 1.0 - (1.0 - self.progress.clamp(0.0, 1.0)).powi(3);
        let pad_x = self.spec.pad_x;
        let pad_y = self.spec.pad_y;
        let inner_max_w = (self.spec.max_width - pad_x * 2.0).max(40.0);

        let text_para = <Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(
            iced::advanced::text::Text {
                content: &self.spec.text,
                bounds: Size::new(inner_max_w, 2000.0),
                size: self.spec.font_size.into(),
                line_height: LineHeight::Relative(1.38),
                font: self.spec.font,
                align_x: iced::advanced::text::Alignment::Left,
                align_y: Vertical::Top,
                shaping: iced::widget::text::Shaping::Advanced,
                wrapping: iced::widget::text::Wrapping::Word,
            },
        );
        let t_sz = text_para.min_bounds();

        let badge_w = if let Some((ref btxt, _, _)) = self.spec.badge {
            let bp = <Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(
                iced::advanced::text::Text {
                    content: btxt,
                    bounds: Size::new(120.0, 40.0),
                    size: 9.5.into(),
                    line_height: LineHeight::Relative(1.0),
                    font: FONT_BOLD,
                    align_x: iced::advanced::text::Alignment::Left,
                    align_y: Vertical::Top,
                    shaping: iced::widget::text::Shaping::Advanced,
                    wrapping: iced::widget::text::Wrapping::None,
                },
            );
            7.0 + bp.min_bounds().width.ceil() + 14.0
        } else {
            0.0
        };

        let card_w = (t_sz.width.ceil() + badge_w + pad_x * 2.0 + 4.0)
            .min(self.spec.max_width)
            .min((bounds.width - 16.0).max(60.0));
        let card_h = (t_sz.height.ceil() + pad_y * 2.0 + 2.0).max(26.0);

        let slide = (1.0 - eased) * 6.0;
        let (mut x, mut y) = match self.spec.position {
            AnimatedTipPosition::Bottom => {
                let cx = self.trigger_bounds.x + (self.trigger_bounds.width - card_w) * 0.5;
                let below_y = self.trigger_bounds.y + self.trigger_bounds.height + self.spec.gap;
                let py = if below_y + card_h <= bounds.height - 10.0 {
                    below_y - slide
                } else {
                    (self.trigger_bounds.y - self.spec.gap - card_h) + slide
                };
                (cx, py)
            }
            AnimatedTipPosition::Right => {
                let rx = self.trigger_bounds.x + self.trigger_bounds.width + self.spec.gap - slide;
                let cy = self.trigger_bounds.y + (self.trigger_bounds.height - card_h) * 0.5;
                (rx, cy)
            }
        };

        x = x.clamp(8.0, (bounds.width - card_w - 8.0).max(8.0));
        y = y.clamp(
            crate::components::title_bar::HEIGHT + 4.0,
            (bounds.height - card_h - 8.0).max(8.0),
        );

        layout::Node::new(Size::new(card_w, card_h)).move_to(Point::new(x, y))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let eased = 1.0 - (1.0 - self.progress.clamp(0.0, 1.0)).powi(3);
        let a = (self.spec.alpha * eased).clamp(0.0, 1.0);
        if a <= 0.002 {
            return;
        }

        let rect = layout.bounds();
        let clip = Rectangle {
            x: (rect.x - 24.0).max(0.0),
            y: (rect.y - 24.0).max(0.0),
            width: rect.width + 48.0,
            height: rect.height + 48.0,
        };

        renderer.with_layer(clip, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: rect,
                    border: Border {
                        color: faded(self.spec.border_color, a),
                        width: 1.0,
                        radius: self.spec.radius.into(),
                    },
                    shadow: Shadow {
                        color: faded(rgba(0x00000090), a),
                        offset: Vector::new(0.0, 4.0 * eased),
                        blur_radius: 14.0 * eased,
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(faded(self.spec.bg_color, a)),
            );

            let inner_w = (rect.width - self.spec.pad_x * 2.0).max(20.0);
            let text_para = <Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(
                iced::advanced::text::Text {
                    content: &self.spec.text,
                    bounds: Size::new(inner_w, 2000.0),
                    size: self.spec.font_size.into(),
                    line_height: LineHeight::Relative(1.38),
                    font: self.spec.font,
                    align_x: iced::advanced::text::Alignment::Left,
                    align_y: Vertical::Top,
                    shaping: iced::widget::text::Shaping::Advanced,
                    wrapping: iced::widget::text::Wrapping::Word,
                },
            );
            let t_sz = text_para.min_bounds();
            let text_y = rect.y + (rect.height - t_sz.height) * 0.5;
            renderer.fill_text(
                iced::advanced::text::Text {
                    content: self.spec.text.clone(),
                    bounds: Size::new(inner_w + 4.0, t_sz.height + 8.0),
                    size: self.spec.font_size.into(),
                    line_height: LineHeight::Relative(1.38),
                    font: self.spec.font,
                    align_x: iced::advanced::text::Alignment::Left,
                    align_y: Vertical::Top,
                    shaping: iced::widget::text::Shaping::Advanced,
                    wrapping: iced::widget::text::Wrapping::Word,
                },
                Point::new(rect.x + self.spec.pad_x, text_y),
                faded(rgb(0xf0ece8), a),
                clip,
            );

            if let Some((ref btxt, bg_col, fg_col)) = self.spec.badge {
                let bp = <Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(
                    iced::advanced::text::Text {
                        content: btxt,
                        bounds: Size::new(120.0, 40.0),
                        size: 9.5.into(),
                        line_height: LineHeight::Relative(1.0),
                        font: FONT_BOLD,
                        align_x: iced::advanced::text::Alignment::Left,
                        align_y: Vertical::Top,
                        shaping: iced::widget::text::Shaping::Advanced,
                        wrapping: iced::widget::text::Wrapping::None,
                    },
                );
                let b_sz = bp.min_bounds();
                let pill_w = b_sz.width.ceil() + 12.0;
                let pill_h = (b_sz.height.ceil() + 6.0).max(16.0);
                let pill_x = rect.x + self.spec.pad_x + t_sz.width.ceil() + 7.0;
                let pill_y = rect.y + (rect.height - pill_h) * 0.5;
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(Point::new(pill_x, pill_y), Size::new(pill_w, pill_h)),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    Background::Color(faded(bg_col, a)),
                );
                renderer.fill_text(
                    iced::advanced::text::Text {
                        content: btxt.clone(),
                        bounds: Size::new(pill_w, pill_h),
                        size: 9.5.into(),
                        line_height: LineHeight::Relative(1.0),
                        font: FONT_BOLD,
                        align_x: iced::advanced::text::Alignment::Left,
                        align_y: Vertical::Top,
                        shaping: iced::widget::text::Shaping::Advanced,
                        wrapping: iced::widget::text::Wrapping::None,
                    },
                    Point::new(pill_x + 6.0, pill_y + (pill_h - b_sz.height) * 0.5),
                    faded(fg_col, a),
                    clip,
                );
            }
        });
    }
}

/// Renders a compact circular `?` badge with a smoothly animated hover tooltip explaining a page or card.
///
/// Returns a zero-sized spacer when the current user has disabled help tooltips in Settings.
pub fn help_icon<'a, M: 'a>(help_key: &'static str, alpha: f32) -> Element<'a, M> {
    if !help_hints_enabled() {
        return space().width(0.0).height(0.0).into();
    }
    let badge = container(
        Canvas::new(HelpQuestionGlyph {
            color: faded(rgb(0xa8a39e), alpha),
        })
        .width(18.0)
        .height(18.0),
    )
    .width(18.0)
    .height(18.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x23262a), alpha))),
        border: Border {
            color: faded(rgba(0xffffff22), alpha),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    });

    animated_tooltip(
        badge,
        AnimatedTipSpec {
            text: crate::i18n::t(help_key).to_string(),
            badge: None,
            max_width: 340.0,
            font: FONT,
            font_size: 11.0,
            border_color: rgb(0x76503f),
            bg_color: rgb(0x1f2226),
            pad_x: 12.0,
            pad_y: 10.0,
            radius: 10.0,
            gap: 6.0,
            delay: Duration::from_millis(60),
            position: AnimatedTipPosition::Bottom,
            alpha,
        },
    )
}

/// Wraps any interactive control with a smoothly animated hover tooltip explaining what it does.
/// Honors the user's `help_hints_enabled` preference and uses a short hover delay (`220 ms`).
pub fn hover_hint<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    tip_key: &'static str,
    alpha: f32,
) -> Element<'a, M> {
    if !help_hints_enabled() {
        return content.into();
    }
    let accent = crate::theme::seasonal_accent_color();
    animated_tooltip(
        content,
        AnimatedTipSpec {
            text: crate::i18n::t(tip_key).to_string(),
            badge: None,
            max_width: 310.0,
            font: FONT,
            font_size: 10.8,
            border_color: Color { a: 0.48, ..accent },
            bg_color: rgb(0x1f2226),
            pad_x: 11.0,
            pad_y: 8.0,
            radius: 9.0,
            gap: 6.0,
            delay: Duration::from_millis(220),
            position: AnimatedTipPosition::Bottom,
            alpha,
        },
    )
}

/// Renders a page header title with a vertically centered `?` help badge directly beside the text.
pub fn page_title_with_help<'a, M: 'a>(
    title_key: &'static str,
    help_key: &'static str,
    size: f32,
    alpha: f32,
) -> Element<'a, M> {
    container(
        row![
            crate::theme::seasonal_gradient_text(crate::i18n::t(title_key), FONT_BOLD, size, alpha),
            help_icon(help_key, alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Vertical::Center)
    .into()
}

/// Renders the signature two-tone `Corevia` display wordmark (`Core` in crisp ivory + `via` in terracotta).
pub fn brand_wordmark<'a, M: 'a>(size: f32, alpha: f32) -> Element<'a, M> {
    if corevia_core::season::active_season() != corevia_core::season::Season::None {
        return crate::theme::seasonal_gradient_text("Corevia", FONT_DISPLAY, size, alpha);
    }
    row![
        iced::widget::text("Core")
            .font(FONT_DISPLAY)
            .size(size)
            .color(faded(rgb(0xf5f2ee), alpha)),
        iced::widget::text("via")
            .font(FONT_DISPLAY)
            .size(size)
            .color(faded(rgb(0xd97757), alpha)),
    ]
    .spacing(0.0)
    .align_y(Vertical::Bottom)
    .into()
}

/// Semantic visual style variant for `action_button` and `confirm_modal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Neutral secondary surface button.
    Default,
    /// High-contrast primary call-to-action button using the theme accent color.
    Primary,
    /// Destructive action button using crimson/rose tones.
    Danger,
}

impl ButtonKind {
    /// Returns the canonical foreground text color for this variant, keeping
    /// the dark background ink color on primary and danger buttons.
    pub fn text_color(self, _disabled: bool) -> Color {
        match self {
            ButtonKind::Primary => rgb(0x211815),
            ButtonKind::Danger => rgb(0x211815),
            ButtonKind::Default => rgb(0xd8d4cf),
        }
    }
}

/// Renders a full-width rounded action button with localized `caption`, proportional font
/// sizing, theme-aware hover/pressed states, and disabled handling.
pub fn action_button<'a, M: Clone + 'a>(
    caption: impl Into<String>,
    kind: ButtonKind,
    height: f32,
    disabled: bool,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    let font_size = (height * 0.29).max(11.0);
    let text_alpha = if disabled && matches!(kind, ButtonKind::Primary | ButtonKind::Danger) {
        alpha * 0.85
    } else if disabled {
        alpha * 0.36
    } else {
        alpha
    };
    let text_color = faded(kind.text_color(disabled), text_alpha);
    let caption = crate::i18n::t_owned(caption.into());

    button(
        label(caption, font_size, text_color)
            .font(FONT_BOLD)
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 8.0,
        right: 8.0,
    })
    .on_press_maybe((!disabled).then_some(on_press))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let danger_hover = if is_light() {
            raw_rgb(0xa3333a)
        } else {
            raw_rgb(0xd45c62)
        };
        let bg = if disabled {
            match kind {
                ButtonKind::Primary => faded(rgb(0xd97757), 0.52),
                ButtonKind::Danger => faded(rgb(0xa35b50), 0.52),
                ButtonKind::Default => rgb(0x292b2e),
            }
        } else {
            match (kind, status) {
                (ButtonKind::Primary, button::Status::Pressed) => rgb(0xb85f46),
                (ButtonKind::Primary, button::Status::Hovered) => rgb(0xe48768),
                (ButtonKind::Primary, _) => rgb(0xd97757),
                (ButtonKind::Danger, button::Status::Pressed) => {
                    if is_light() {
                        raw_rgb(0x8e2b31)
                    } else {
                        raw_rgb(0xa83b41)
                    }
                }
                (ButtonKind::Danger, button::Status::Hovered) => danger_hover,
                (ButtonKind::Danger, _) => rgb(0xa35b50),
                (ButtonKind::Default, button::Status::Hovered | button::Status::Pressed) => {
                    if is_light() {
                        rgb(0x282b30)
                    } else {
                        rgb(0x343638)
                    }
                }
                (ButtonKind::Default, _) => {
                    if is_light() {
                        rgb(0x1b1d20)
                    } else {
                        rgb(0x222426)
                    }
                }
            }
        };

        let border_color = if disabled {
            rgba(0xffffff14)
        } else {
            match (kind, hovered) {
                (ButtonKind::Primary, true) => rgb(0xe48768),
                (ButtonKind::Primary, false) => rgb(0xd97757),
                (ButtonKind::Danger, true) => danger_hover,
                (ButtonKind::Danger, false) => rgb(0xa35b50),
                (ButtonKind::Default, true) => rgb(0x6b5d56),
                (ButtonKind::Default, false) => rgb(0x49403c),
            }
        };

        let shadow = if is_light() && !disabled && matches!(kind, ButtonKind::Default) {
            Shadow {
                color: Color::from_rgba8(0x28, 0x18, 0x12, 0.05 * alpha),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 3.0,
            }
        } else {
            Shadow::default()
        };

        button::Style {
            background: Some(Background::Color(faded(bg, alpha))),
            text_color,
            border: Border {
                color: faded(border_color, alpha),
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow,
            ..button::Style::default()
        }
    })
    .into()
}

static SPINNER_EPOCH: OnceLock<Instant> = OnceLock::new();

struct ProgressRingSpinner {
    elapsed: f32,
    color: Color,
}

impl<M> canvas::Program<M> for ProgressRingSpinner {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = (bounds.width.min(bounds.height) * 0.5 - 2.0).max(2.0);

        // Windows 11 Fluent ProgressRing indeterminate arc:
        // 1.333s cycle where the arc stretches from ~18 deg to ~250 deg and contracts back.
        let cycle = 1.333_f32;
        let cycle_index = (self.elapsed / cycle).floor();
        let phase = (self.elapsed % cycle) / cycle;
        let smooth = |x: f32| x * x * (3.0 - 2.0 * x);
        let (head_extra, tail_extra) = if phase < 0.5 {
            (smooth(phase * 2.0), 0.0)
        } else {
            (1.0, smooth((phase - 0.5) * 2.0))
        };
        let base_rot = self.elapsed * (std::f32::consts::TAU / 2.0);
        let min_arc = 0.32_f32;
        let max_extra = std::f32::consts::PI * 1.25;
        let start = base_rot + (cycle_index + tail_extra) * max_extra;
        let sweep = min_arc + (head_extra - tail_extra) * max_extra;

        let arc = Path::new(|b| {
            let segments = 28;
            for i in 0..=segments {
                let t = start + sweep * (i as f32 / segments as f32);
                let pt = Point::new(center.x + radius * t.cos(), center.y + radius * t.sin());
                if i == 0 {
                    b.move_to(pt);
                } else {
                    b.line_to(pt);
                }
            }
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_color(self.color)
                .with_width(2.0)
                .with_line_cap(LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a continuous Windows 11 Fluent `ProgressRing` spinner driven by a process-wide epoch.
pub fn loading_spinner<'a, M: 'a>(size: f32, color: Color, now: Instant) -> Element<'a, M> {
    let epoch = *SPINNER_EPOCH.get_or_init(Instant::now);
    let elapsed = now.saturating_duration_since(epoch).as_secs_f32();
    Canvas::new(ProgressRingSpinner { elapsed, color })
        .width(size)
        .height(size)
        .into()
}

/// Renders a `ButtonKind::Default` refresh button that shows a spinning `ProgressRing`
/// alongside `"common.refreshing"` while `loading` is `true`.
pub fn refresh_button_labeled<'a, M: Clone + 'a>(
    idle_caption: impl Into<String>,
    height: f32,
    loading: bool,
    on_press: M,
    alpha: f32,
    now: Instant,
) -> Element<'a, M> {
    if !loading {
        return action_button(idle_caption, ButtonKind::Default, height, false, on_press, alpha);
    }

    let font_size = (height * 0.29).max(11.0);
    let text_color = faded(ButtonKind::Default.text_color(true), alpha);
    let spinner_size = (height * 0.34).clamp(12.0, 16.0);

    button(
        container(
            row![
                loading_spinner(spinner_size, faded(rgb(0xd97757), alpha), now),
                text(crate::i18n::t("common.refreshing"))
                    .font(FONT_BOLD)
                    .size(font_size)
                    .color(text_color),
            ]
            .spacing(7.0)
            .align_y(Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 8.0,
        right: 8.0,
    })
    .style(move |_, _| button::Style {
        background: Some(Background::Color(faded(rgb(0x292b2e), alpha))),
        text_color,
        border: Border {
            color: faded(rgba(0xffffff14), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
        ..button::Style::default()
    })
    .into()
}

/// Renders a standard `"common.refresh"` button with an animated `ProgressRing` while `loading`.
pub fn refresh_button<'a, M: Clone + 'a>(
    height: f32,
    loading: bool,
    on_press: M,
    alpha: f32,
    now: Instant,
) -> Element<'a, M> {
    refresh_button_labeled("common.refresh", height, loading, on_press, alpha, now)
}

/// Wraps `content` in a clickable card button with optional `fixed_height` and an
/// `overdue_accent` crimson border highlight.
pub fn interactive_card<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    padding: f32,
    fixed_height: Option<f32>,
    overdue_accent: bool,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    let eff_pad = if crate::theme::is_compact() {
        (padding * 0.72).max(8.0)
    } else {
        padding
    };
    let mut inner = container(content).padding(eff_pad).width(Length::Fill);
    if let Some(h) = fixed_height {
        inner = inner.height(h);
    }

    let mut btn = button(inner)
        .width(Length::Fill)
        .padding(0.0)
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let border = if overdue_accent {
                if hovered {
                    rgba(0xe18b79aa)
                } else {
                    rgba(0xe18b7952)
                }
            } else if hovered {
                rgba(0xffffff38)
            } else {
                rgba(0xffffff16)
            };

            button::Style {
                background: Some(Background::Color(faded(rgb(0x212428), alpha))),
                border: Border {
                    color: faded(border, alpha),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..button::Style::default()
            }
        });

    if let Some(h) = fixed_height {
        btn = btn.height(h);
    }

    btn.into()
}

/// Custom single-child widget that tracks pointer hover state locally in the widget tree
/// and animates background/border redraws without intercepting child clicks.
struct HoverSurface<'a, M> {
    content: Element<'a, M>,
    idle_bg: Color,
    hover_bg: Color,
    idle_border: Color,
    hover_border: Color,
    radius: f32,
    alpha: f32,
}

#[derive(Default)]
struct HoverSurfaceState {
    hovered: bool,
}

/// Delegates standard single-child `Widget` methods (`layout`, `children`, `diff`,
/// `operate`, `mouse_interaction`, `overlay`) to `self.$field`.
macro_rules! delegate_single_child_widget {
    ($field:ident) => {
        fn layout(
            &mut self,
            tree: &mut Tree,
            renderer: &Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            self.$field
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, limits)
        }

        fn children(&self) -> Vec<Tree> {
            vec![Tree::new(&self.$field)]
        }

        fn diff(&self, tree: &mut Tree) {
            tree.diff_children(std::slice::from_ref(&self.$field));
        }

        fn operate(
            &mut self,
            tree: &mut Tree,
            layout: Layout<'_>,
            renderer: &Renderer,
            operation: &mut dyn Operation,
        ) {
            self.$field
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, operation);
        }

        fn mouse_interaction(
            &self,
            tree: &Tree,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
            renderer: &Renderer,
        ) -> mouse::Interaction {
            self.$field.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }

        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut Tree,
            layout: Layout<'b>,
            renderer: &Renderer,
            viewport: &Rectangle,
            translation: Vector,
        ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
            self.$field.as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            )
        }
    };
}

impl<'a, M> Widget<M, Theme, Renderer> for HoverSurface<'a, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    delegate_single_child_widget!(content);

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let hovered = cursor.is_over(bounds);
        let _ = self.hover_bg;
        let bg = faded(self.idle_bg, self.alpha);
        let border_color = faded(
            if hovered {
                self.hover_border
            } else {
                self.idle_border
            },
            self.alpha,
        );

        let shadow = if is_light() && self.radius >= 10.0 && self.idle_bg.r > 0.96 && self.idle_bg.g > 0.96 && self.idle_bg.b > 0.96 {
            card_shadow(self.alpha)
        } else {
            Shadow::default()
        };

        iced::advanced::Renderer::fill_quad(
            renderer,
            renderer::Quad {
                bounds,
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: self.radius.into(),
                },
                shadow,
                snap: true,
            },
            Background::Color(bg),
        );

        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HoverSurfaceState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(HoverSurfaceState::default())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<HoverSurfaceState>();
        let now_hovered = cursor.is_over(layout.bounds());
        if now_hovered != state.hovered {
            state.hovered = now_hovered;
            shell.request_redraw();
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
}

/// Wraps `content` in a `HoverSurface` transitioning between `idle_*` and `hover_*` colors.
pub fn hover_surface<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    idle_bg: Color,
    hover_bg: Color,
    idle_border: Color,
    hover_border: Color,
    radius: f32,
    alpha: f32,
) -> Element<'a, M> {
    Element::new(HoverSurface {
        content: content.into(),
        idle_bg,
        hover_bg,
        idle_border,
        hover_border,
        radius,
        alpha,
    })
}

/// Renders a standard inner item card using `hover_surface` with `12.0 px` corners.
pub fn item_card_surface<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    padding: Padding,
    alpha: f32,
) -> Element<'a, M> {
    let wrapped = container(content).padding(padding).width(Length::Fill);
    hover_surface(
        wrapped,
        rgb(0x25282c),
        rgb(0x2d3034),
        rgba(0xffffff18),
        rgba(0xffffff2a),
        12.0,
        alpha,
    )
}

/// Renders a top-level panel card using `hover_surface` with an optional custom `(idle, hover)` border.
pub fn panel_card_surface<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    padding: Padding,
    accent_border: Option<(Color, Color)>,
    alpha: f32,
) -> Element<'a, M> {
    let (idle_b, hover_b) = accent_border.unwrap_or((rgba(0xffffff20), rgba(0xffffff38)));
    let wrapped = container(content).padding(padding).width(Length::Fill);
    let surface = hover_surface(
        wrapped,
        rgb(0x1b1d20),
        rgb(0x23262a),
        idle_b,
        hover_b,
        10.0,
        alpha,
    );
    iced::widget::stack![
        surface,
        crate::components::spotlight::border_glow(10.0, alpha),
    ]
    .width(Length::Fill)
    .into()
}

/// Lock-free per-page vertical scroll offset cache (bit-packed `f32` per `Page::index()`).
///
/// Array length (`20`) must match `PAGE_COUNT` in `crate::views::shell`.
static PAGE_SCROLL_Y: [AtomicU32; 20] = [const { AtomicU32::new(0) }; 20];
static PAGE_SCROLL_OVERFLOW: [AtomicU32; 20] = [const { AtomicU32::new(0) }; 20];
static PAGE_SCROLL_DRAW_GEN: [AtomicU32; 20] = [const { AtomicU32::new(0) }; 20];
static PENDING_WHEEL_PAGE: AtomicU32 = AtomicU32::new(u32::MAX);
static PENDING_WHEEL_DELTA: AtomicU32 = AtomicU32::new(0);

/// Queues a smooth inertial mouse-wheel delta (in logical pixels) for `page_idx`.
fn push_pending_wheel(page_idx: usize, delta_y: f32) {
    let prev_page = PENDING_WHEEL_PAGE.swap(page_idx as u32, Ordering::Relaxed);
    let prev_delta = if prev_page == page_idx as u32 {
        f32::from_bits(PENDING_WHEEL_DELTA.load(Ordering::Relaxed))
    } else {
        0.0
    };
    PENDING_WHEEL_DELTA.store((prev_delta + delta_y).to_bits(), Ordering::Relaxed);
}

/// Returns `true` when an unconsumed smooth mouse-wheel impulse is waiting.
pub fn has_pending_wheel() -> bool {
    PENDING_WHEEL_PAGE.load(Ordering::Relaxed) != u32::MAX
}

/// Takes and clears any queued mouse-wheel impulse `(page_idx, delta_y)`.
pub fn take_pending_wheel() -> Option<(usize, f32)> {
    let page = PENDING_WHEEL_PAGE.swap(u32::MAX, Ordering::Relaxed);
    if page == u32::MAX {
        return None;
    }
    let delta = f32::from_bits(PENDING_WHEEL_DELTA.swap(0.0_f32.to_bits(), Ordering::Relaxed));
    if delta.abs() <= 0.001 {
        None
    } else {
        Some((page as usize, delta))
    }
}

/// Records the current vertical scroll offset `y` (clamped `>= 0.0`) for `page_idx`.
pub fn set_page_scroll_y(page_idx: usize, y: f32) {
    if let Some(slot) = PAGE_SCROLL_Y.get(page_idx) {
        slot.store(y.max(0.0).to_bits(), Ordering::Relaxed);
    }
}

/// Records the latest scrollable vertical overflow (`content_h - viewport_h`, clamped `>= 0.0`).
fn set_page_scroll_overflow(page_idx: usize, overflow: f32) {
    if let Some(slot) = PAGE_SCROLL_OVERFLOW.get(page_idx) {
        slot.store(overflow.max(0.0).to_bits(), Ordering::Relaxed);
    }
}

/// Increments the layout/draw generation counter for `page_idx`.
fn bump_page_scroll_draw_gen(page_idx: usize) {
    if let Some(slot) = PAGE_SCROLL_DRAW_GEN.get(page_idx) {
        slot.fetch_add(1, Ordering::Relaxed);
    }
}

/// Reads the latest layout/draw generation counter for `page_idx`.
pub fn get_page_scroll_draw_gen(page_idx: usize) -> u32 {
    PAGE_SCROLL_DRAW_GEN
        .get(page_idx)
        .map(|slot| slot.load(Ordering::Relaxed))
        .unwrap_or(0)
}

/// Resets all cached page scroll offsets and overflows to `0.0` (e.g., on sign-out).
pub fn reset_all_page_scrolls() {
    for slot in &PAGE_SCROLL_Y {
        slot.store(0.0_f32.to_bits(), Ordering::Relaxed);
    }
    for slot in &PAGE_SCROLL_OVERFLOW {
        slot.store(0.0_f32.to_bits(), Ordering::Relaxed);
    }
}

/// Reads the cached vertical scroll offset for `page_idx`.
pub fn get_page_scroll_y(page_idx: usize) -> f32 {
    PAGE_SCROLL_Y
        .get(page_idx)
        .map(|slot| f32::from_bits(slot.load(Ordering::Relaxed)))
        .unwrap_or(0.0)
}

/// Reads the latest vertical scrollable overflow for `page_idx`.
pub fn get_page_scroll_overflow(page_idx: usize) -> f32 {
    PAGE_SCROLL_OVERFLOW
        .get(page_idx)
        .map(|slot| f32::from_bits(slot.load(Ordering::Relaxed)))
        .unwrap_or(0.0)
}

/// Wrapper widget that renders a GPU WGSL variable-radius progressive blur at the top and
/// bottom edges of a scrollable viewport whenever content overflows.
struct GaussianScrollEdge<'a, M> {
    content: Element<'a, M>,
    blur: Element<'a, M>,
    page_idx: usize,
    right_inset: f32,
    alpha: f32,
}

impl<'a, M> Widget<M, Theme, Renderer> for GaussianScrollEdge<'a, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn size_hint(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content), Tree::new(&self.blur)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content, &self.blur]);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content_node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = content_node.size();
        let edge_w = (size.width - self.right_inset).max(0.0);
        let blur_limits = layout::Limits::new(Size::ZERO, Size::new(edge_w, size.height));
        let blur_node = self
            .blur
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &blur_limits);
        layout::Node::with_children(size, vec![content_node, blur_node])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(content_layout) = layout.children().next() else {
            return;
        };
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            content_layout,
            cursor,
            viewport,
        );

        if self.alpha <= 0.001 {
            return;
        }

        let bounds = content_layout.bounds();
        let Some(scroll_inner) = content_layout.children().next() else {
            return;
        };
        let content_h = scroll_inner.bounds().height;
        let overflow = (content_h - bounds.height).max(0.0);
        set_page_scroll_overflow(self.page_idx, overflow);
        bump_page_scroll_draw_gen(self.page_idx);
        let raw_y = get_page_scroll_y(self.page_idx);
        if raw_y > overflow {
            set_page_scroll_y(self.page_idx, overflow);
        }
        if overflow <= 4.0 {
            return;
        }

        let edge_w = (bounds.width - self.right_inset).max(0.0);
        if edge_w <= 16.0 {
            return;
        }

        if let Some(blur_layout) = layout.children().nth(1) {
            let blur_bounds = Rectangle {
                x: bounds.x,
                y: bounds.y,
                width: edge_w,
                height: bounds.height,
            };
            iced::advanced::Renderer::with_layer(renderer, blur_bounds, |renderer| {
                self.blur.as_widget().draw(
                    &tree.children[1],
                    renderer,
                    theme,
                    style,
                    blur_layout,
                    cursor,
                    &blur_bounds,
                );
            });
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let Some(content_layout) = layout.children().next() else {
            return;
        };
        if let Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { y, .. },
        }) = event
            && cursor.is_over(content_layout.bounds())
            && y.abs() > 0.001
            && get_page_scroll_overflow(self.page_idx) > 1.0
        {
            push_pending_wheel(self.page_idx, -y * 84.0);
            shell.capture_event();
            return;
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            content_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map(|cl| {
                self.content
                    .as_widget()
                    .mouse_interaction(&tree.children[0], cl, cursor, viewport, renderer)
            })
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(cl) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], cl, renderer, operation);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let cl = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], cl, renderer, viewport, translation)
    }
}

/// Returns the shared vertical scrollbar style with reveal-on-hover/drag behavior:
/// invisible when idle, subtle on area hover, crisp on scrollbar hover, terracotta on drag.
fn app_scroll_style(
    bar_width: f32,
    alpha: f32,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    let radius = (bar_width / 2.0).max(2.0);
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let (thumb, rail_bg) = match status {
            scrollable::Status::Dragged {
                is_vertical_scrollbar_dragged: true,
                ..
            } => (
                faded(rgb(0xd97757), alpha),
                Some(Background::Color(faded(rgba(0xffffff0a), alpha))),
            ),
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered: true,
                ..
            } => (
                faded(rgba(0xffffff64), alpha),
                Some(Background::Color(faded(rgba(0xffffff08), alpha))),
            ),
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered: false,
                ..
            } => (faded(rgba(0xffffff26), alpha), None),
            _ => (Color::TRANSPARENT, None),
        };

        style.container = container::Style::default();
        style.vertical_rail.background = rail_bg;
        style.vertical_rail.border = Border {
            radius: radius.into(),
            ..Border::default()
        };
        style.vertical_rail.scroller.background = Background::Color(thumb);
        style.vertical_rail.scroller.border = Border {
            radius: radius.into(),
            ..Border::default()
        };
        style.horizontal_rail.background = None;
        style.gap = None;
        style
    }
}

/// Wraps `content` in a vertical `scrollable` styled with `app_scroll_style`.
pub fn app_scroll<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    bar_width: f32,
    right_pad: f32,
    bottom_pad: f32,
    alpha: f32,
) -> Element<'a, M> {
    let w = bar_width.clamp(3.0, 5.0);
    scrollable(
        container(content)
            .width(Length::Fill)
            .padding(Padding {
                top: 0.0,
                bottom: bottom_pad,
                left: 0.0,
                right: right_pad,
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(w)
            .scroller_width(w)
            .margin(2.0),
    ))
    .style(app_scroll_style(w, alpha))
    .into()
}

/// Wraps a top-level `Page`'s content in a tracked vertical `scrollable` (`page.scroll_id()`)
/// decorated with `GaussianScrollEdge` overflow shadows.
pub fn page_scroll<'a>(
    page: Page,
    content: impl Into<Element<'a, Message>>,
    bar_width: f32,
    right_pad: f32,
    bottom_pad: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let w = bar_width.clamp(3.0, 5.0);
    let scroller = scrollable(
        container(content)
            .width(Length::Fill)
            .padding(Padding {
                top: 2.0,
                bottom: bottom_pad,
                left: 0.0,
                right: right_pad,
            }),
    )
    .id(page.scroll_id())
    .on_scroll(move |vp| Message::PageScrolled(page, vp))
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(w)
            .scroller_width(w)
            .margin(2.0),
    ))
    .style(app_scroll_style(w, alpha));

    Element::new(GaussianScrollEdge {
        content: scroller.into(),
        blur: crate::components::scroll_blur::view(page.index(), alpha),
        page_idx: page.index(),
        right_inset: right_pad,
        alpha,
    })
}

/// Stacks a sticky page `header` above a `page_scroll` body with standard page padding.
pub fn paged_header_layout<'a, M: 'a>(
    header: impl Into<Element<'a, M>>,
    scroll: Element<'a, M>,
    pad: f32,
    ww: f32,
    ph: f32,
) -> Element<'a, M> {
    column![
        container(crate::components::animation::stagger_block(header, 0))
            .padding(Padding {
                top: 24.0,
                bottom: 14.0,
                left: pad,
                right: pad,
            })
            .width(Length::Fill),
        container(crate::components::animation::stagger_block(scroll, 1))
            .padding(Padding {
                top: 0.0,
                bottom: 16.0,
                left: pad,
                right: pad - 11.0_f32.min(pad),
            })
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(ww)
    .height(ph)
    .into()
}

/// Renders a rounded status/stage filter pill button used in list toolbars.
pub fn filter_pill<'a, M: Clone + 'a>(
    label_str: &'a str,
    active: bool,
    msg: M,
    alpha: f32,
) -> Element<'a, M> {
    button(
        text(crate::i18n::t_str(label_str))
            .font(if active { FONT_SEMIBOLD } else { FONT })
            .size(10.0)
            .color(faded(
                if active { rgb(0xd97757) } else { rgb(0xa5a19d) },
                alpha,
            )),
    )
    .padding(Padding {
        top: 6.0,
        bottom: 6.0,
        left: 11.0,
        right: 11.0,
    })
    .on_press(msg)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(faded(
            if active { rgb(0x30231f) } else { rgb(0x1f2226) },
            alpha,
        ))),
        border: Border {
            color: faded(
                if active {
                    rgb(0xd97757)
                } else {
                    rgba(0xffffff18)
                },
                alpha,
            ),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..button::Style::default()
    })
    .into()
}

struct SearchGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for SearchGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let stroke = Stroke::default()
            .with_width(2.0)
            .with_color(self.color)
            .with_line_cap(LineCap::Round);

        frame.stroke(&Path::circle(Point::new(8.0, 21.0), 6.5), stroke);
        frame.stroke(
            &Path::line(Point::new(13.0, 26.0), Point::new(19.0, 32.0)),
            stroke,
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a search `text_input` with an overlaid magnifying-glass canvas icon and localized `placeholder`.
pub fn search_box<'a, M: Clone + 'a>(
    placeholder: &'a str,
    value: &'a str,
    on_input: fn(String) -> M,
    alpha: f32,
) -> Element<'a, M> {
    let placeholder = crate::i18n::t_str(placeholder);
    let has_value = !value.is_empty();
    let input = text_input(&placeholder, value)
        .on_input(on_input)
        .font(FONT)
        .size(11)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 15.0,
            bottom: 15.0,
            left: 46.0,
            right: if has_value { 38.0 } else { 14.0 },
        })
        .width(Length::Fill)
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            let hovered = matches!(status, text_input::Status::Hovered);

            text_input::Style {
                background: Background::Color(faded(
                    if focused {
                        if is_light() { rgb(0x1b1d20) } else { rgb(0x25282c) }
                    } else if hovered {
                        if is_light() { rgb(0x1b1d20) } else { rgb(0x202327) }
                    } else {
                        rgb(0x1a1d20)
                    },
                    alpha,
                )),
                border: crate::components::styles::field_border(
                    focused,
                    hovered,
                    rgba(0xffffff32),
                    rgba(0xffffff18),
                    1.0,
                    10.0,
                    alpha,
                ),
                icon: Color::TRANSPARENT,
                placeholder: faded(rgb(0x6b7075), alpha),
                value: faded(rgb(0xf1eeea), alpha),
                selection: rgba(0xd9775755),
            }
        });

    let icon = container(
        Canvas::new(SearchGlyph {
            color: faded(rgb(0x92969a), alpha),
        })
        .width(22.0)
        .height(48.0),
    )
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 15.0,
        right: 0.0,
    });

    if has_value {
        let clear_btn = container(
            button(
                iced::widget::text("×")
                    .font(FONT_SEMIBOLD)
                    .size(14.0)
                    .color(faded(rgb(0xa8a39e), alpha)),
            )
            .padding([4, 8])
            .on_press(on_input(String::new()))
            .style(crate::components::styles::ghost_button_style(6.0, alpha)),
        )
        .width(Length::Fill)
        .height(48.0)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Center)
        .padding(Padding {
            right: 8.0,
            ..Padding::ZERO
        });

        container(stack![
            container(input).width(Length::Fill).height(48.0),
            icon,
            clear_btn
        ])
        .width(Length::Fill)
        .height(48.0)
        .into()
    } else {
        container(stack![container(input).width(Length::Fill).height(48.0), icon])
            .width(Length::Fill)
            .height(48.0)
            .into()
    }
}

fn build_highlighted<'a, M: 'a, S: AsRef<str> + text::IntoFragment<'a>>(
    prefix: S,
    matched: S,
    suffix: S,
    size: f32,
    base_color: Color,
    alpha: f32,
) -> Element<'a, M> {
    let mut parts: Vec<Element<'a, M>> = Vec::new();
    let push_plain = |parts: &mut Vec<Element<'a, M>>, seg: S| {
        if !seg.as_ref().is_empty() {
            parts.push(
                text(seg)
                    .font(FONT)
                    .size(size)
                    .color(faded(base_color, alpha))
                    .into(),
            );
        }
    };
    push_plain(&mut parts, prefix);
    let accent = crate::theme::seasonal_accent_color();
    let match_fg = if is_light() {
        crate::theme::mix(accent, Color::BLACK, 0.28)
    } else {
        crate::theme::mix(accent, Color::WHITE, 0.36)
    };
    parts.push(
        container(
            text(matched)
                .font(FONT_BOLD)
                .size(size)
                .color(faded(match_fg, alpha)),
        )
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 3.0,
            right: 3.0,
        })
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(accent, 0.26 * alpha))),
            border: Border {
                color: faded(accent, 0.45 * alpha),
                width: 0.8,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        })
        .into(),
    );
    push_plain(&mut parts, suffix);

    row(parts)
        .spacing(0.0)
        .align_y(Vertical::Center)
        .into()
}

/// Splits `value` on `query_lower` (when `active` is `true`) and highlights the matched substring
/// inside a tinted pill.
pub fn highlighted_text<'a, M: 'a>(
    value: &'a str,
    query_lower: &str,
    active: bool,
    size: f32,
    base_color: Color,
    alpha: f32,
) -> Element<'a, M> {
    if active && !query_lower.is_empty() {
        let (prefix, matched, suffix) = split_highlight(value, query_lower);
        if !matched.is_empty() {
            return build_highlighted(prefix, matched, suffix, size, base_color, alpha);
        }
    }
    text(value)
        .font(FONT)
        .size(size)
        .color(faded(base_color, alpha))
        .into()
}

/// Owned-`String` variant of `highlighted_text` for dynamically formatted field values.
pub fn highlighted_owned<'a, M: 'a>(
    value: String,
    query_lower: &str,
    active: bool,
    size: f32,
    base_color: Color,
    alpha: f32,
) -> Element<'a, M> {
    if active && !query_lower.is_empty() {
        let (prefix, matched, suffix) = split_highlight(&value, query_lower);
        if !matched.is_empty() {
            return build_highlighted(
                prefix.to_string(),
                matched.to_string(),
                suffix.to_string(),
                size,
                base_color,
                alpha,
            );
        }
    }
    text(value)
        .font(FONT)
        .size(size)
        .color(faded(base_color, alpha))
        .into()
}

/// Renders a tinted rounded badge chip with optional search-query match highlighting inside.
pub fn highlighted_chip<'a, M: 'a>(
    caption: &'a str,
    query_lower: &str,
    active: bool,
    tint: Color,
    alpha: f32,
) -> Element<'a, M> {
    let bg = faded(tint, 0.16 * alpha);
    let border = faded(tint, 0.45 * alpha);

    container(highlighted_text(
        caption,
        query_lower,
        active,
        9.0,
        tint,
        alpha,
    ))
    .height(22.0)
    .align_y(Vertical::Center)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 11.0,
        right: 11.0,
    })
    .style(crate::components::styles::bordered_surface_style(
        bg, border, 11.0, 1.0,
    ))
    .into()
}

/// Renders a full-width `48 px` dropdown trigger button with localized `caption` and animated chevron.
pub fn dropdown_trigger<'a, M: Clone + 'a>(
    caption: &'a str,
    open: bool,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    button(
        row![
            label(caption, 11.0, faded(rgb(0xf3f0ec), alpha)).font(FONT_MEDIUM),
            container(chevron_icon(
                open,
                faded(if open { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(48.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 14.0,
        right: 14.0,
    })
    .on_press(on_press)
    .style(crate::components::styles::dropdown_trigger_style(
        open,
        false,
        rgb(0x1a1d20),
        rgba(0xffffff18),
        alpha,
    ))
    .into()
}

/// Button style for rows inside `dropdown_menu`, distinguishing `selected` and hovered states.
pub fn dropdown_option_style(
    selected: bool,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgb(0x34373b), alpha)
            } else if selected {
                faded(rgb(0x2c2f33), alpha)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Renders the text label for a dropdown option, switching weight and brightness when `selected`.
pub fn dropdown_option_label<'a>(
    caption: impl text::IntoFragment<'a>,
    selected: bool,
    alpha: f32,
) -> text::Text<'a> {
    label(
        caption,
        11.0,
        faded(if selected { rgb(0xf5f2ee) } else { rgb(0xc8c4bf) }, alpha),
    )
    .font(if selected { FONT_SEMIBOLD } else { FONT })
}

/// Appends a trailing accent checkmark icon to `parts` when `selected` is `true`.
pub fn push_dropdown_check<'a, M: 'a>(
    parts: &mut Vec<Element<'a, M>>,
    selected: bool,
    alpha: f32,
) {
    if selected {
        parts.push(
            container(check_icon(faded(rgb(0xd97757), alpha)))
                .height(Length::Fill)
                .align_y(Vertical::Center)
                .into(),
        );
    }
}

/// Renders a selectable `36 px` dropdown menu row with localized `caption` and optional checkmark.
pub fn dropdown_option<'a, M: Clone + 'a>(
    caption: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    let mut parts: Vec<Element<'a, M>> = vec![dropdown_option_label(caption, selected, alpha).into()];
    push_dropdown_check(&mut parts, selected, alpha);

    button(row(parts).spacing(8.0).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(36.0)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 12.0,
            right: 12.0,
        })
        .on_press(on_press)
        .style(dropdown_option_style(selected, alpha))
        .into()
}

/// Custom widget pairing a trigger element (`children[0]`) with an animated floating
/// overlay (`children[1]`) positioned cleanly inside the viewport.
struct AnchoredDropdown<'a, M> {
    children: Vec<Element<'a, M>>,
    open: bool,
    min_width: f32,
    max_height: f32,
    alpha: f32,
    on_close: M,
}

struct DropdownState {
    was_open: bool,
    anim: Animation<bool>,
    last_now: Instant,
}

impl Default for DropdownState {
    fn default() -> Self {
        Self {
            was_open: false,
            anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(220)),
            last_now: Instant::now(),
        }
    }
}

impl<'a, M: Clone + 'a> Widget<M, Theme, Renderer> for AnchoredDropdown<'a, M> {
    fn size(&self) -> Size<Length> {
        self.children[0].as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.children[0].as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<DropdownState>();
        if self.open != state.was_open {
            let now = Instant::now();
            state.was_open = self.open;
            state.anim.go_mut(self.open, now);
            state.last_now = now;
        }

        self.children[0]
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.children[0].as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DropdownState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(DropdownState::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.children[0]
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<DropdownState>();
        let now = match event {
            Event::Window(iced::window::Event::RedrawRequested(t)) => *t,
            _ => Instant::now(),
        };

        if self.open != state.was_open {
            state.was_open = self.open;
            state.anim.go_mut(self.open, now);
            shell.request_redraw();
        }
        state.last_now = now;
        if state.anim.is_animating(now) {
            shell.request_redraw();
        }

        self.children[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.children[0].as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let state = tree.state.downcast_ref::<DropdownState>();
        let progress = state.anim.interpolate(0.0, 1.0, state.last_now);

        if self.children.len() < 2 || (!self.open && progress <= 0.001) {
            return self.children[0].as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        }

        let bounds = layout.bounds();
        let trigger_bounds = Rectangle {
            x: bounds.x + translation.x,
            y: bounds.y + translation.y,
            width: bounds.width,
            height: bounds.height,
        };

        let (_, rest_children) = self.children.split_at_mut(1);
        let (_, rest_trees) = tree.children.split_at_mut(1);

        Some(overlay::Element::new(Box::new(DropdownOverlay {
            menu: &mut rest_children[0],
            tree: &mut rest_trees[0],
            trigger_bounds,
            viewport: *viewport,
            min_width: self.min_width,
            max_height: self.max_height,
            open: self.open,
            progress,
            opened_above: false,
            alpha: self.alpha,
            on_close: self.on_close.clone(),
        })))
    }
}

/// Overlay implementation for `AnchoredDropdown` that measures available space below/above
/// the trigger, clips/fades during open/close animation, and emits `on_close` on outside clicks.
struct DropdownOverlay<'a, 'b, M> {
    menu: &'a mut Element<'b, M>,
    tree: &'a mut Tree,
    trigger_bounds: Rectangle,
    viewport: Rectangle,
    min_width: f32,
    max_height: f32,
    open: bool,
    progress: f32,
    opened_above: bool,
    alpha: f32,
    on_close: M,
}

impl<'a, 'b, M: Clone + 'b> overlay::Overlay<M, Theme, Renderer> for DropdownOverlay<'a, 'b, M> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let gap = 6.0;
        let top_limit = crate::components::title_bar::HEIGHT + 8.0;
        let menu_w = self
            .min_width
            .max(self.trigger_bounds.width)
            .min((bounds.width - 16.0).max(120.0));

        let initial_limits = layout::Limits::new(
            Size::new(menu_w, 0.0),
            Size::new(menu_w, self.max_height.max(60.0)),
        );
        let mut node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &initial_limits);
        let natural_h = node.size().height;

        let trigger_bottom = self.trigger_bounds.y + self.trigger_bounds.height;
        let limit_bottom = (self.viewport.y + self.viewport.height).min(bounds.height - 12.0);
        let space_below = (limit_bottom - trigger_bottom - gap).max(0.0);
        let space_above = (self.trigger_bounds.y - top_limit - gap).max(0.0);

        let slide = (1.0 - self.progress) * 10.0;

        let (opened_above, avail_h) = if natural_h <= space_below {
            (false, None)
        } else if space_above >= natural_h || space_above > space_below {
            (true, Some(space_above.min(self.max_height).max(48.0)))
        } else {
            let h = (bounds.height - trigger_bottom - gap - 12.0)
                .min(self.max_height)
                .max(60.0);
            (false, Some(h))
        };
        self.opened_above = opened_above;

        if let Some(avail_h) = avail_h
            && natural_h > avail_h
        {
            let limits =
                layout::Limits::new(Size::new(menu_w, 0.0), Size::new(menu_w, avail_h));
            node = self
                .menu
                .as_widget_mut()
                .layout(self.tree, renderer, &limits);
        }

        let menu_y = if opened_above {
            (self.trigger_bounds.y - gap - node.size().height + slide).max(top_limit)
        } else {
            trigger_bottom + gap - slide
        };

        let menu_x = self
            .trigger_bounds
            .x
            .clamp(8.0, (bounds.width - menu_w - 8.0).max(8.0));

        node.move_to(Point::new(menu_x, menu_y))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let t = self.progress.clamp(0.0, 1.0);
        let eff = self.alpha * t;
        if eff <= 0.001 {
            return;
        }

        let full = layout.bounds();
        let vis_h = (full.height * (0.76 + 0.24 * t)).max(1.0);
        let clip_bounds = Rectangle {
            x: full.x,
            y: if self.opened_above {
                full.y + full.height - vis_h
            } else {
                full.y
            },
            width: full.width,
            height: vis_h,
        };

        let popup_bg = if is_light() {
            rgb(0x1b1d20)
        } else {
            rgb(0x212428)
        };

        iced::advanced::Renderer::fill_quad(
            renderer,
            renderer::Quad {
                bounds: clip_bounds,
                border: Border {
                    color: faded(rgba(0xffffff2c), eff),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                shadow: Shadow {
                    color: faded(rgba(0x00000099), eff),
                    offset: Vector::new(0.0, if self.opened_above { -6.0 } else { 8.0 } * t),
                    blur_radius: 20.0 * t,
                },
                snap: true,
            },
            Background::Color(faded(popup_bg, eff)),
        );

        iced::advanced::Renderer::with_layer(renderer, clip_bounds, |renderer| {
            self.menu.as_widget().draw(
                self.tree,
                renderer,
                theme,
                style,
                layout,
                cursor,
                &clip_bounds,
            );

            if t < 0.999 {
                iced::advanced::Renderer::fill_quad(
                    renderer,
                    renderer::Quad {
                        bounds: clip_bounds,
                        border: Border {
                            radius: 10.0.into(),
                            ..Border::default()
                        },
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    Background::Color(faded(popup_bg, (1.0 - t) * 0.94 * self.alpha)),
                );
            }
        });
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.menu
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        if !self.open {
            return;
        }

        let menu_bounds = layout.bounds();

        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) && !cursor.is_over(menu_bounds)
        {
            if !cursor.is_over(self.trigger_bounds) {
                shell.publish(self.on_close.clone());
                shell.capture_event();
            }
            return;
        }

        self.menu.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &menu_bounds,
        );

        if cursor.is_over(menu_bounds)
            && matches!(
                event,
                Event::Mouse(
                    mouse::Event::ButtonPressed(_)
                        | mouse::Event::ButtonReleased(_)
                        | mouse::Event::WheelScrolled { .. }
                )
            )
        {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !self.open {
            return mouse::Interaction::None;
        }
        let menu_bounds = layout.bounds();
        if cursor.is_over(menu_bounds) {
            let inner = self
                .menu
                .as_widget()
                .mouse_interaction(self.tree, layout, cursor, &menu_bounds, renderer);
            if inner == mouse::Interaction::None {
                mouse::Interaction::Idle
            } else {
                inner
            }
        } else {
            mouse::Interaction::None
        }
    }
}

/// Attaches an animated floating `popup_content` overlay to `trigger`, automatically choosing
/// below- or above-trigger placement and dismissing via `on_close` on outside clicks.
pub fn anchored_popup<'a, M: Clone + 'a>(
    trigger: impl Into<Element<'a, M>>,
    open: bool,
    popup_content: impl FnOnce() -> Element<'a, M>,
    min_width: f32,
    max_height: f32,
    alpha: f32,
    on_close: M,
) -> Element<'a, M> {
    let children = vec![trigger.into(), popup_content()];

    Element::new(AnchoredDropdown {
        children,
        open,
        min_width,
        max_height,
        alpha,
        on_close,
    })
}

/// Convenience wrapper around `anchored_popup` that arranges `options` in a vertically
/// scrollable menu constrained to `max_height`.
pub fn dropdown_menu<'a, M: Clone + 'a>(
    trigger: impl Into<Element<'a, M>>,
    open: bool,
    options: impl FnOnce() -> Vec<Element<'a, M>>,
    max_height: f32,
    alpha: f32,
    on_close: M,
) -> Element<'a, M> {
    anchored_popup(
        trigger,
        open,
        || {
            let list = column(options()).spacing(4.0).width(Length::Fill);
            container(
                scrollable(container(list).width(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Shrink)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new()
                            .width(3.0)
                            .scroller_width(3.0)
                            .margin(2.0)
                            .spacing(4.0),
                    ))
                    .style(app_scroll_style(3.0, alpha)),
            )
            .padding(6.0)
            .width(Length::Fill)
            .height(Length::Shrink)
            .into()
        },
        0.0,
        max_height,
        alpha,
        on_close,
    )
}

/// Renders a localized uppercase-feel tracked form field label, styling a trailing `'*'`
/// in crimson to denote required fields.
pub fn field_caption<'a, M: 'a>(caption: &str, alpha: f32) -> Element<'a, M> {
    let translated = crate::i18n::t_str(caption);
    let trimmed = translated.trim_end();
    if let Some(base) = trimmed.strip_suffix('*') {
        let base = base.trim_end();
        container(
            row![
                text(spaced(base, 0.5, 10.0))
                    .font(FONT_MEDIUM)
                    .size(10.0)
                    .color(faded(rgb(0xa8a39e), alpha))
                    .height(Length::Fill)
                    .align_y(Vertical::Center),
                text("*")
                    .font(FONT_BOLD)
                    .size(11.0)
                    .color(faded(rgb(0xe18b79), alpha))
                    .height(Length::Fill)
                    .align_y(Vertical::Center),
            ]
            .spacing(4.0)
            .align_y(Vertical::Center)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(16.0)
        .into()
    } else {
        container(
            label(
                spaced(&translated, 0.5, 10.0),
                10.0,
                faded(rgb(0xa8a39e), alpha),
            )
            .font(FONT_MEDIUM),
        )
        .width(Length::Fill)
        .height(16.0)
        .into()
    }
}

/// Renders a labeled `54 px` text input field with localized `caption` and `placeholder`.
pub fn form_field<'a, M: Clone + 'a>(
    caption: &str,
    placeholder: &'a str,
    value: &'a str,
    secure: bool,
    on_input: impl Fn(String) -> M + 'a,
    alpha: f32,
) -> Element<'a, M> {
    let placeholder = crate::i18n::t_str(placeholder);
    let input = text_input(&placeholder, value)
        .secure(secure)
        .on_input(on_input)
        .font(FONT)
        .size(12)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 18.0,
            bottom: 18.0,
            left: 16.0,
            right: 16.0,
        })
        .width(Length::Fill)
        .style(crate::components::styles::form_input_style(alpha));

    column![
        field_caption(caption, alpha),
        space().height(8.0),
        container(input).width(Length::Fill).height(54.0),
    ]
    .width(Length::Fill)
    .into()
}

/// Renders a clean native macOS status indicator (`6.5 px` colored dot + localized label,
/// zero heavy filled pill boxes or side stripes).
pub fn chip<'a, M: 'a>(caption: impl Into<String>, tint: Color, alpha: f32) -> Element<'a, M> {
    let dot = container(space().width(6.5).height(6.5))
        .width(6.5)
        .height(6.5)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(tint, alpha))),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    container(
        row![
            dot,
            text(crate::i18n::t_owned(caption.into()))
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(rgb(0xc8c4bf), alpha)),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center),
    )
    .height(20.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 2.0,
        right: 4.0,
    })
    .align_y(Vertical::Center)
    .into()
}

/// Renders a compact terracotta unread-count pill badge (e.g., `3` or `99+`).
pub fn unread_badge<'a, M: 'a>(count: usize, alpha: f32) -> Element<'a, M> {
    container(
        text(corevia_core::notifications::badge_text(count))
            .font(FONT_BOLD)
            .size(9.0)
            .color(faded(rgb(0x1a1d21), alpha)),
    )
    .padding(Padding {
        top: 2.0,
        bottom: 2.0,
        left: 6.0,
        right: 6.0,
    })
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0xd97757), alpha))),
        border: Border {
            radius: 9.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// Computes a deterministic curated `(bg, fg, border)` avatar color triplet from `initials`.
fn avatar_palette(initials: &str, light: bool) -> (Color, Color, Color) {
    let mut hash: u32 = 2_166_136_261;
    for b in initials.bytes() {
        hash ^= u32::from(b.to_ascii_uppercase());
        hash = hash.wrapping_mul(16_777_619);
    }
    // 8 harmonious muted-rich tones (dark_bg, dark_fg, light_bg, light_fg)
    const SWATCHES: [(u32, u32, u32, u32); 8] = [
        (0x3a241d, 0xf2b59f, 0xf9e5dc, 0x9d4425), // Terracotta
        (0x1b332e, 0x8cd9c5, 0xdcf4ee, 0x186352), // Emerald Teal
        (0x212c3f, 0x99bce8, 0xe1ecfa, 0x264e86), // Nordic Blue
        (0x31233c, 0xc7a3e6, 0xf0e4fa, 0x613285), // Plum Violet
        (0x392f1b, 0xebc682, 0xfbf0d8, 0x825914), // Warm Amber
        (0x3a212b, 0xeb9eb9, 0xfbe3ec, 0x8f2c52), // Dusty Rose
        (0x1f3425, 0x94d4a6, 0xe0f5e6, 0x226638), // Forest Sage
        (0x243138, 0x97c7d9, 0xe2f1f6, 0x225a6e), // Slate Cyan
    ];
    let (d_bg, d_fg, l_bg, l_fg) = SWATCHES[(hash as usize) % SWATCHES.len()];
    if light {
        let fg = crate::theme::raw_rgb(l_fg);
        (crate::theme::raw_rgb(l_bg), fg, Color { a: 0.28, ..fg })
    } else {
        let fg = crate::theme::raw_rgb(d_fg);
        (crate::theme::raw_rgb(d_bg), fg, Color { a: 0.32, ..fg })
    }
}

/// Renders a circular user avatar of diameter `size`, displaying `photo` if loaded or
/// centered `initials` (`"?"` when empty) inside a deterministic color-tinted circle.
pub fn person_avatar<'a, M: 'a>(
    size: f32,
    photo: Option<&'a image::Handle>,
    initials: &str,
    alpha: f32,
) -> Element<'a, M> {
    let fallback = if initials.is_empty() {
        "?".to_string()
    } else {
        initials.to_string()
    };
    let has_photo = photo.is_some();
    let (bg_col, fg_col, border_col) = if has_photo {
        (rgb(0x2a2d31), rgb(0xc8c4bf), rgba(0xffffff24))
    } else {
        avatar_palette(&fallback, crate::theme::is_light())
    };

    let inner: Element<'a, M> = match photo {
        Some(handle) => image(handle.clone())
            .width(size)
            .height(size)
            .content_fit(ContentFit::Cover)
            .opacity(alpha)
            .into(),
        None => label(fallback, size * 0.36, faded(fg_col, alpha))
            .font(FONT_SEMIBOLD)
            .align_x(Horizontal::Center)
            .into(),
    };

    let bg_fill = if has_photo {
        Background::Color(faded(bg_col, alpha))
    } else {
        let top_col = crate::theme::mix(bg_col, fg_col, 0.16);
        let bot_col = crate::theme::mix(bg_col, Color::from_rgb8(0x0d, 0x0f, 0x12), 0.22);
        Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
                .add_stop(0.0, faded(top_col, alpha))
                .add_stop(1.0, faded(bot_col, alpha)),
        ))
    };

    container(inner)
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(bg_fill),
            border: Border {
                color: faded(border_col, alpha),
                width: 1.0,
                radius: (size / 2.0).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Renders a smoothly animated pill toggle switch (`42x22 px`) with spring-like thumb glide,
/// subtle horizontal squish, and interpolated accent track color.
pub fn animated_toggle<'a, M: Clone + 'a>(
    enabled: bool,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    Element::new(AnimatedToggle {
        enabled,
        on_press,
        alpha,
    })
}

struct AnimatedToggle<M> {
    enabled: bool,
    on_press: M,
    alpha: f32,
}

#[derive(Debug, Clone)]
struct AnimatedToggleState {
    progress: f32,
    last_tick: Instant,
    hovered: bool,
}

impl<M: Clone> Widget<M, Theme, Renderer> for AnimatedToggle<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<AnimatedToggleState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(AnimatedToggleState {
            progress: if self.enabled { 1.0 } else { 0.0 },
            last_tick: Instant::now(),
            hovered: false,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(42.0), Length::Fixed(22.0))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::new(42.0, 22.0))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<AnimatedToggleState>();
        let bounds = layout.bounds();
        let is_over = cursor.is_over(bounds);
        if is_over != st.hovered {
            st.hovered = is_over;
            shell.request_redraw();
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && is_over
        {
            shell.publish(self.on_press.clone());
            shell.capture_event();
            shell.request_redraw();
        }
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            let dt = now
                .saturating_duration_since(st.last_tick)
                .as_secs_f32()
                .min(0.05);
            st.last_tick = *now;
            let target = if self.enabled { 1.0 } else { 0.0 };
            let diff = target - st.progress;
            if diff.abs() > 0.002 {
                let step = (dt / 0.16).min(1.0);
                st.progress = (st.progress + diff.signum() * step.min(diff.abs())).clamp(0.0, 1.0);
                shell.request_redraw();
            } else {
                st.progress = target;
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_ref::<AnimatedToggleState>();
        let rect = layout.bounds();
        let raw = st.progress.clamp(0.0, 1.0);
        // Smooth EaseOutCubic glide
        let eased = if self.enabled {
            1.0 - (1.0 - raw).powi(3)
        } else {
            raw.powi(3)
        };
        let off_track = if st.hovered {
            rgba(0xffffff30)
        } else {
            rgba(0xffffff22)
        };
        let on_track = if st.hovered {
            rgb(0xe48768)
        } else {
            rgb(0xd97757)
        };
        let track_col = crate::theme::mix(off_track, on_track, eased);
        renderer.fill_quad(
            renderer::Quad {
                bounds: rect,
                border: Border {
                    color: faded(rgba(0xffffff20), self.alpha),
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..renderer::Quad::default()
            },
            Background::Color(faded(track_col, self.alpha)),
        );

        // Mid-flight horizontal thumb squish
        let squish = (raw * std::f32::consts::PI).sin() * 3.0;
        let thumb_w = 16.0 + squish;
        let thumb_h = 16.0;
        let travel = (rect.width - 6.0 - thumb_w).max(0.0);
        let thumb_x = rect.x + 3.0 + travel * eased;
        let thumb_y = rect.y + (rect.height - thumb_h) * 0.5;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(Point::new(thumb_x, thumb_y), Size::new(thumb_w, thumb_h)),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                shadow: Shadow {
                    color: faded(rgba(0x00000040), self.alpha),
                    offset: Vector::new(0.0, 1.0),
                    blur_radius: 3.0,
                },
                ..renderer::Quad::default()
            },
            Background::Color(faded(Color::from_rgb8(0xf8, 0xf7, 0xf5), self.alpha)),
        );
    }
}

/// Renders a `1.0 px` full-width horizontal rule tinted by `color` and scaled by `alpha`.
pub fn divider<'a, M: 'a>(color: Color, alpha: f32) -> Element<'a, M> {
    container(space())
        .width(Length::Fill)
        .height(1.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(color, alpha))),
            ..container::Style::default()
        })
        .into()
}

struct ChevronGlyph {
    up: bool,
    color: Color,
}

impl<M> canvas::Program<M> for ChevronGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let path = Path::new(|b| {
            if self.up {
                b.move_to(Point::new(1.0, 8.0));
                b.line_to(Point::new(7.0, 2.0));
                b.line_to(Point::new(13.0, 8.0));
            } else {
                b.move_to(Point::new(1.0, 2.0));
                b.line_to(Point::new(7.0, 8.0));
                b.line_to(Point::new(13.0, 2.0));
            }
        });

        frame.stroke(
            &path,
            Stroke::default()
                .with_width(2.0)
                .with_color(self.color)
                .with_line_cap(LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a `14×10` vector chevron pointing up (`up == true`) or down (`up == false`).
pub fn chevron_icon<'a, M: 'a>(up: bool, color: Color) -> Element<'a, M> {
    Canvas::new(ChevronGlyph { up, color })
        .width(14.0)
        .height(10.0)
        .into()
}

struct CheckGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for CheckGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let path = Path::new(|b| {
            b.move_to(Point::new(1.0, 6.0));
            b.line_to(Point::new(5.0, 10.0));
            b.line_to(Point::new(12.0, 1.0));
        });

        frame.stroke(
            &path,
            Stroke::default()
                .with_width(2.0)
                .with_color(self.color)
                .with_line_cap(LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a `13×11` vector checkmark icon in `color`.
pub fn check_icon<'a, M: 'a>(color: Color) -> Element<'a, M> {
    Canvas::new(CheckGlyph { color })
        .width(13.0)
        .height(11.0)
        .into()
}

struct CloseGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for CloseGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let stroke = Stroke::default()
            .with_width(2.0)
            .with_color(self.color)
            .with_line_cap(LineCap::Round);

        frame.stroke(
            &Path::line(Point::new(10.0, 10.0), Point::new(24.0, 24.0)),
            stroke,
        );
        frame.stroke(
            &Path::line(Point::new(24.0, 10.0), Point::new(10.0, 24.0)),
            stroke,
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a `34×34` circular close (`×`) icon button for modal headers.
pub fn close_circle_button<'a, M: Clone + 'a>(on_press: M, alpha: f32) -> Element<'a, M> {
    button(
        Canvas::new(CloseGlyph {
            color: faded(rgb(0xa5a19d), alpha),
        })
        .width(34.0)
        .height(34.0),
    )
    .width(34.0)
    .height(34.0)
    .padding(0.0)
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgb(0x2d3034), alpha)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                color: faded(
                    if hovered {
                        rgba(0xffffff24)
                    } else {
                        Color::TRANSPARENT
                    },
                    alpha,
                ),
                width: 1.0,
                radius: 17.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Wraps modal body `content` in a vertical `scrollable` bounded by `max_height`.
pub fn modal_scroll<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    max_height: f32,
    alpha: f32,
) -> Element<'a, M> {
    let bar_width = 4.0;

    container(
        scrollable(container(content).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Shrink)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(bar_width)
                    .scroller_width(bar_width)
                    .margin(2.0)
                    .spacing(6.0),
            ))
            .style(app_scroll_style(bar_width, alpha)),
    )
    .width(Length::Fill)
    .height(Length::Shrink)
    .max_height(max_height)
    .into()
}

/// Renders a centered modal dialog over a plain dark scrim, animating scale/slide with `progress`.
///
/// Clicking the scrim triggers `on_close`; clicking inside the dialog card triggers `noop` to
/// prevent click-through dismissal.
#[allow(clippy::too_many_arguments)]
pub fn modal_dialog<'a, M: Clone + 'a>(
    size: Size,
    max_width: f32,
    max_height: f32,
    progress: f32,
    shell_alpha: f32,
    title: impl Into<String>,
    subtitle: Option<String>,
    header_badge: Option<Element<'a, M>>,
    body: Element<'a, M>,
    error_text: Option<&'a str>,
    footer: Element<'a, M>,
    on_close: M,
    noop: M,
) -> Element<'a, M> {
    let card_alpha = (progress * 1.25).clamp(0.0, 1.0) * shell_alpha;
    let scrim_alpha = progress * shell_alpha;
    if scrim_alpha <= 0.001 && card_alpha <= 0.001 {
        return space().into();
    }

    let top_min = crate::components::title_bar::HEIGHT + 8.0;
    let panel_w = (size.width - 32.0).min(max_width).max(240.0);
    let avail_h = (size.height - top_min - 24.0).min(max_height).max(200.0);

    let has_subtitle = subtitle.as_deref().is_some_and(|s| !s.is_empty());
    let has_error = error_text.is_some_and(|s| !s.is_empty());

    let mut title_col: Vec<Element<'a, M>> = vec![text(crate::i18n::t_owned(title.into()))
        .font(FONT_BOLD)
        .size(16.5)
        .color(faded(rgb(0xf5f2ee), card_alpha))
        .width(Length::Fill)
        .into()];

    if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
        title_col.push(
            text(crate::i18n::t_owned(sub))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), card_alpha))
                .width(Length::Fill)
                .into(),
        );
    }

    let mut header_items: Vec<Element<'a, M>> = vec![column(title_col)
        .spacing(3.0)
        .width(Length::Fill)
        .into()];

    if let Some(badge) = header_badge {
        header_items.push(container(badge).align_y(Vertical::Center).into());
    }

    header_items.push(close_circle_button(on_close.clone(), card_alpha));

    let header = row(header_items)
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill);

    let chrome_h = 48.0
        + if has_subtitle { 48.0 } else { 36.0 }
        + 2.0
        + 44.0
        + if has_error { 32.0 } else { 0.0 }
        + if has_error { 60.0 } else { 48.0 };
    let max_body_h = (avail_h - chrome_h).max(80.0);

    let mut modal_rows: Vec<Element<'a, M>> = vec![
        header.into(),
        divider(rgba(0xffffff18), card_alpha),
        modal_scroll(body, max_body_h, card_alpha),
    ];

    if let Some(err) = error_text.filter(|s| !s.is_empty()) {
        modal_rows.push(
            text(crate::i18n::t_str(err))
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(rgb(0xe18b79), card_alpha))
                .width(Length::Fill)
                .into(),
        );
    }

    modal_rows.push(divider(rgba(0xffffff18), card_alpha));
    modal_rows.push(container(footer).width(Length::Fill).height(44.0).into());

    let card = iced::widget::opaque(
        mouse_area(
            container(column(modal_rows).spacing(12.0).width(Length::Fill))
                .width(panel_w)
                .height(Length::Shrink)
                .padding(24.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgb(0x1a1d21), card_alpha))),
                    border: Border {
                        color: faded(rgba(0xffffff26), card_alpha),
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    shadow: modal_shadow(card_alpha),
                    ..container::Style::default()
                }),
        )
        .on_press(noop),
    );

    let scrim = mouse_area(crate::components::kawase_blur::view(scrim_alpha)).on_press(on_close);

    let centered = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: (top_min - (1.0 - progress) * 28.0).max(0.0),
            bottom: 16.0,
            left: 16.0,
            right: 16.0,
        })
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center);

    iced::widget::opaque(
        stack![scrim, centered]
            .width(Length::Fill)
            .height(Length::Fill),
    )
}

/// Builds a compact confirmation dialog (Cancel + Confirm) on top of `modal_dialog`,
/// disabling both buttons while `busy` is `true`.
#[allow(clippy::too_many_arguments)]
pub fn confirm_modal<'a, M: Clone + 'a>(
    size: Size,
    progress: f32,
    shell_alpha: f32,
    title: impl Into<String>,
    subtitle: Option<String>,
    message: impl Into<String>,
    confirm_caption: impl Into<String>,
    confirm_kind: ButtonKind,
    busy: bool,
    on_cancel: M,
    on_confirm: M,
    noop: M,
) -> Element<'a, M> {
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let body = container(
        text(crate::i18n::t_owned(message.into()))
            .font(FONT)
            .size(11.0)
            .color(faded(rgb(0xa5a19d), alpha))
            .width(Length::Fill),
    )
    .padding(Padding {
        top: 4.0,
        bottom: 4.0,
        left: 0.0,
        right: 0.0,
    })
    .width(Length::Fill)
    .into();

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            busy,
            on_cancel.clone(),
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            confirm_caption,
            confirm_kind,
            44.0,
            busy,
            on_confirm,
            alpha,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        440.0,
        360.0,
        progress,
        shell_alpha,
        title,
        subtitle,
        None,
        body,
        None,
        footer,
        on_cancel,
        noop,
    )
}

/// Approximates a circular arc around `center` from `start_angle` to `end_angle` (radians)
/// using `steps` line segments for canvas gauges and spinners.
pub fn arc_polyline(
    center: Point,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    steps: usize,
) -> Path {
    Path::new(|b| {
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let angle = start_angle + (end_angle - start_angle) * t;
            let pt = Point::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            );

            if i == 0 {
                b.move_to(pt);
            } else {
                b.line_to(pt);
            }
        }
    })
}

/// Button style for clickable list/timeline rows with subtle accent border feedback on hover.
pub fn row_item_button_style(
    interactive: bool,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered =
            interactive && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered {
                    rgb(0x282b30)
                } else {
                    rgb(0x1f2226)
                },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if hovered {
                        rgba(0xd9775766)
                    } else {
                        rgba(0xffffff12)
                    },
                    alpha,
                ),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Positions a floating popover card at `(panel_x, panel_y)` with width `panel_w` above a
/// full-screen transparent backdrop that emits `on_close` when clicked outside the card.
#[allow(clippy::too_many_arguments)]
pub fn popover_overlay<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    panel_w: f32,
    panel_x: f32,
    panel_y: f32,
    progress: f32,
    alpha: f32,
    on_noop: M,
    on_close: M,
) -> Element<'a, M> {
    let card = iced::widget::opaque(
        mouse_area(crate::components::kawase_blur::frosted_glass(
            container(content)
                .padding(16.0)
                .width(panel_w)
                .height(Length::Shrink)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(
                        rgb(0x1a1d21),
                        (if is_light() { 0.56 } else { 0.48 }) * alpha,
                    ))),
                    border: Border {
                        color: faded(rgba(0xffffff28), alpha),
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    shadow: Shadow {
                        color: faded(rgba(0x000000b8), alpha),
                        offset: Vector::new(0.0, 14.0 * progress),
                        blur_radius: 34.0 * progress,
                    },
                    ..container::Style::default()
                }),
            alpha,
            14.0,
        ))
        .on_press(on_noop),
    );

    let dismiss_bg = mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_close);

    iced::widget::opaque(
        stack![
            dismiss_bg,
            pin(container(card).width(panel_w).height(Length::Shrink))
                .x(panel_x)
                .y(panel_y - (1.0 - progress) * 8.0)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
}

/// Shared entity attachments card (upload, download, delete) used by Client and Order detail modals.
pub fn entity_attachments_section(
    attachments: &[corevia_core::flexibility::AttachmentEntry],
    busy: bool,
    on_upload: Message,
    on_delete: impl Fn(i64) -> Message,
    alpha: f32,
) -> Element<'_, Message> {
    let mut rows = column![
        row![
            row![
                crate::i18n::text("clients.attachments_title")
                    .size(11.5)
                    .font(FONT_SEMIBOLD)
                    .color(faded(rgb(0xf0ece8), alpha)),
                help_icon("help.card.attachments", alpha),
            ]
            .spacing(6.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            container(action_button(
                "clients.attachment_upload",
                ButtonKind::Default,
                26.0,
                busy,
                on_upload,
                alpha,
            ))
            .width(126.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    if attachments.is_empty() {
        rows = rows.push(
            crate::i18n::text("clients.attachments_empty")
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for att in attachments {
            let kb = (att.size_bytes + 1023) / 1024;
            rows = rows.push(
                row![
                    column![
                        text(&att.file_name)
                            .size(10.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        text(format!("{} KB · {}", kb, att.content_type))
                            .size(9.5)
                            .font(FONT_LIGHT)
                            .color(faded(rgb(0x898d91), alpha)),
                    ]
                    .spacing(1.0)
                    .width(Length::Fill),
                    container(action_button(
                        "common.download",
                        ButtonKind::Default,
                        24.0,
                        busy,
                        Message::EntityDownloadAttachment(att.id, att.file_name.clone()),
                        alpha,
                    ))
                    .width(92.0),
                    container(action_button(
                        "common.delete",
                        ButtonKind::Danger,
                        24.0,
                        busy,
                        on_delete(att.id),
                        alpha,
                    ))
                    .width(84.0),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            );
        }
    }

    container(rows)
        .padding([10, 12])
        .width(Length::Fill)
        .style(crate::components::styles::bordered_surface_style(
            rgb(0x1f2226),
            rgb(0x2c2f33),
            10.0,
            alpha,
        ))
        .into()
}

/// Shared Envers revision history row with optional visual diff and Restore action.
pub fn revision_entry_row<'a>(
    revision: i64,
    timestamp: &str,
    summary: String,
    diffs: &[String],
    restore_msg: Option<Message>,
    busy: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let ts = timestamp.get(..16).unwrap_or(timestamp).replace('T', " ");
    let mut info_col = column![
        text(format!("{} #{} · {}", crate::i18n::t("clients.revision_label"), revision, ts))
            .size(10.5)
            .font(FONT_SEMIBOLD)
            .color(faded(rgb(0xf0ece8), alpha)),
        text(summary)
            .size(9.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(2.0)
    .width(Length::Fill);

    if !diffs.is_empty() {
        info_col = info_col.push(
            text(diffs.join(" · "))
                .size(9.0)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xd97757), alpha)),
        );
    }

    let mut r = row![info_col].spacing(8.0).align_y(Vertical::Center);
    if let Some(msg) = restore_msg {
        r = r.push(
            container(action_button(
                "clients.revision_restore",
                ButtonKind::Default,
                26.0,
                busy,
                msg,
                alpha,
            ))
            .width(108.0),
        );
    }
    r.into()
}

/// Shared selectable terracotta pill button used for permissions, actions, currencies, and roles.
pub fn pill_toggle(
    label: &str,
    active: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'_, Message> {
    let bg = if active { rgb(0x30231f) } else { rgb(0x212428) };
    let bd = if active { rgb(0xd97757) } else { rgba(0xffffff16) };
    let fg = if active { rgb(0xf2dcd3) } else { rgb(0xa8a39e) };
    button(
        text(label)
            .size(10.5)
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .color(faded(fg, alpha)),
    )
    .padding([6, 12])
    .on_press(on_press)
    .style(move |_, _| crate::components::styles::bordered_button_style(bg, bd, 8.0, alpha))
    .into()
}

/// Vector icon glyph variants for compact macOS-style card row action buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ActionIconKind {
    Open,
    Edit,
    Delete,
    Download,
    Check,
    Restore,
    Copy,
    Comment,
}

struct ActionIconCanvas {
    kind: ActionIconKind,
    color: Color,
}

impl canvas::Program<Message> for ActionIconCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let s = side / 18.0;
        let ox = (bounds.width - side) * 0.5;
        let oy = (bounds.height - side) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);
        let stroke = Stroke::default()
            .with_width((1.45 * s).max(1.2))
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);

        match self.kind {
            ActionIconKind::Open => {
                // Crisp open/inspect eye glyph
                let upper = Path::new(|b| {
                    b.move_to(p(2.2, 9.0));
                    b.bezier_curve_to(p(4.6, 4.6), p(13.4, 4.6), p(15.8, 9.0));
                    b.bezier_curve_to(p(13.4, 13.4), p(4.6, 13.4), p(2.2, 9.0));
                    b.close();
                });
                frame.stroke(&upper, stroke);
                frame.stroke(&Path::circle(p(9.0, 9.0), 2.1 * s), stroke);
            }
            ActionIconKind::Edit => {
                // Crisp diagonal pencil
                let pen = Path::new(|b| {
                    b.move_to(p(3.2, 14.8));
                    b.line_to(p(4.4, 10.9));
                    b.line_to(p(12.2, 3.1));
                    b.line_to(p(14.9, 5.8));
                    b.line_to(p(7.1, 13.6));
                    b.close();
                });
                frame.stroke(&pen, stroke);
                frame.stroke(&Path::line(p(10.6, 4.7), p(13.3, 7.4)), stroke);
            }
            ActionIconKind::Delete => {
                // Minimalist trash bin
                frame.stroke(&Path::line(p(3.2, 5.2), p(14.8, 5.2)), stroke);
                let lid = Path::new(|b| {
                    b.move_to(p(6.8, 5.2));
                    b.line_to(p(7.4, 3.3));
                    b.line_to(p(10.6, 3.3));
                    b.line_to(p(11.2, 5.2));
                });
                frame.stroke(&lid, stroke);
                let bin = Path::new(|b| {
                    b.move_to(p(4.8, 5.2));
                    b.line_to(p(5.5, 14.6));
                    b.line_to(p(12.5, 14.6));
                    b.line_to(p(13.2, 5.2));
                });
                frame.stroke(&bin, stroke);
                frame.stroke(&Path::line(p(7.6, 8.0), p(7.8, 12.2)), stroke);
                frame.stroke(&Path::line(p(10.4, 8.0), p(10.2, 12.2)), stroke);
            }
            ActionIconKind::Download => {
                frame.stroke(&Path::line(p(9.0, 3.0), p(9.0, 11.4)), stroke);
                let tip = Path::new(|b| {
                    b.move_to(p(5.8, 8.4));
                    b.line_to(p(9.0, 11.6));
                    b.line_to(p(12.2, 8.4));
                });
                frame.stroke(&tip, stroke);
                let tray = Path::new(|b| {
                    b.move_to(p(3.4, 12.2));
                    b.line_to(p(3.4, 14.6));
                    b.line_to(p(14.6, 14.6));
                    b.line_to(p(14.6, 12.2));
                });
                frame.stroke(&tray, stroke);
            }
            ActionIconKind::Check => {
                let chk = Path::new(|b| {
                    b.move_to(p(3.8, 9.2));
                    b.line_to(p(7.4, 12.8));
                    b.line_to(p(14.4, 5.4));
                });
                frame.stroke(&chk, stroke);
            }
            ActionIconKind::Restore => {
                let arc = Path::new(|b| {
                    b.move_to(p(4.2, 7.6));
                    b.bezier_curve_to(p(5.6, 3.8), p(11.6, 3.4), p(13.8, 6.8));
                    b.bezier_curve_to(p(15.6, 9.8), p(13.4, 14.2), p(9.0, 14.4));
                    b.bezier_curve_to(p(6.4, 14.5), p(4.5, 13.0), p(3.8, 11.0));
                });
                frame.stroke(&arc, stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(3.6, 4.4));
                    b.line_to(p(4.2, 7.6));
                    b.line_to(p(7.4, 7.2));
                });
                frame.stroke(&arrow, stroke);
            }
            ActionIconKind::Copy => {
                let front = Path::rounded_rectangle(p(6.4, 6.2), Size::new(8.2 * s, 8.8 * s), (2.0 * s).into());
                frame.stroke(&front, stroke);
                let back = Path::new(|b| {
                    b.move_to(p(4.6, 11.4));
                    b.line_to(p(3.6, 11.4));
                    b.line_to(p(3.6, 3.2));
                    b.line_to(p(11.2, 3.2));
                    b.line_to(p(11.2, 4.4));
                });
                frame.stroke(&back, stroke);
            }
            ActionIconKind::Comment => {
                let bubble = Path::new(|b| {
                    b.move_to(p(4.0, 4.2));
                    b.line_to(p(14.0, 4.2));
                    b.line_to(p(14.0, 11.8));
                    b.line_to(p(8.2, 11.8));
                    b.line_to(p(5.0, 14.6));
                    b.line_to(p(5.0, 11.8));
                    b.line_to(p(4.0, 11.8));
                    b.close();
                });
                frame.stroke(&bubble, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders a compact `28x28` macOS-style vector icon action button for card rows.
pub fn vector_icon_button<'a>(
    kind: ActionIconKind,
    btn_kind: ButtonKind,
    disabled: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let icon_color = match btn_kind {
        ButtonKind::Danger => rgb(0xe18b79),
        ButtonKind::Primary => rgb(0xd97757),
        ButtonKind::Default => rgb(0xb8b4af),
    };
    let effective_alpha = if disabled { alpha * 0.42 } else { alpha };

    let icon: Element<'a, Message> = Canvas::new(ActionIconCanvas {
        kind,
        color: faded(icon_color, effective_alpha),
    })
    .width(15.0)
    .height(15.0)
    .into();

    let btn = button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(28.0)
    .height(28.0)
    .padding(0.0)
    .style(move |_, status| {
        let hovered = !disabled && matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (bg, border) = if hovered {
            match btn_kind {
                ButtonKind::Danger => (rgba(0xe18b7922), rgba(0xe18b7966)),
                ButtonKind::Primary => (rgba(0xd9775722), rgba(0xd9775766)),
                ButtonKind::Default => (rgba(0xffffff12), rgba(0xffffff2c)),
            }
        } else {
            (rgba(0xffffff06), rgba(0xffffff12))
        };
        button::Style {
            background: Some(Background::Color(faded(bg, effective_alpha))),
            border: Border {
                color: faded(border, effective_alpha),
                width: 1.0,
                radius: 7.0.into(),
            },
            ..button::Style::default()
        }
    });

    if disabled {
        btn.into()
    } else {
        btn.on_press(on_press).into()
    }
}

struct CircleCheckboxCanvas {
    progress: f32,
    ring_color: Color,
    fill_color: Color,
    alpha: f32,
}

impl canvas::Program<Message> for CircleCheckboxCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let center = Point::new(cx, cy);
        let base_r = (bounds.width.min(bounds.height) * 0.5 - 2.5).max(5.0);
        let t = self.progress.clamp(0.0, 1.0);

        // Subtle outer celebration pulse while checking
        if t > 0.05 && t < 0.95 {
            let pulse_r = base_r + t * 3.2;
            let pulse_a = (1.0 - t) * 0.45 * self.alpha;
            frame.stroke(
                &Path::circle(center, pulse_r),
                Stroke::default()
                    .with_width(1.2)
                    .with_color(faded(self.fill_color, pulse_a)),
            );
        }

        // Base ring (fades smoothly into filled emerald circle)
        let stroke_col = crate::theme::mix(self.ring_color, self.fill_color, t);
        frame.stroke(
            &Path::circle(center, base_r),
            Stroke::default()
                .with_width(1.6)
                .with_color(faded(stroke_col, self.alpha)),
        );

        // Animated expanding fill
        if t > 0.01 {
            let fill_r = base_r * (0.25 + 0.75 * t);
            frame.fill(
                &Path::circle(center, fill_r),
                faded(self.fill_color, t * self.alpha),
            );
        }

        // Progressive vector checkmark stroke drawing from t = 0.22..1.0
        if t > 0.22 {
            let ct = ((t - 0.22) / 0.78).clamp(0.0, 1.0);
            let p0 = Point::new(cx - base_r * 0.42, cy + base_r * 0.04);
            let p1 = Point::new(cx - base_r * 0.10, cy + base_r * 0.38);
            let p2 = Point::new(cx + base_r * 0.44, cy - base_r * 0.30);

            let check_path = Path::new(|b| {
                b.move_to(p0);
                if ct <= 0.42 {
                    let k = ct / 0.42;
                    b.line_to(Point::new(p0.x + (p1.x - p0.x) * k, p0.y + (p1.y - p0.y) * k));
                } else {
                    let k = (ct - 0.42) / 0.58;
                    b.line_to(p1);
                    b.line_to(Point::new(p1.x + (p2.x - p1.x) * k, p1.y + (p2.y - p1.y) * k));
                }
            });
            frame.stroke(
                &check_path,
                Stroke::default()
                    .with_width(1.75)
                    .with_color(faded(Color::from_rgb8(0x16, 0x19, 0x17), self.alpha))
                    .with_line_cap(LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Renders an interactive animated circular checkbox (`22x22 px`) for macOS Reminders-style tasks.
pub fn animated_circle_checkbox<'a>(
    progress: f32,
    ring_color: Color,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let canvas_el: Element<'a, Message> = Canvas::new(CircleCheckboxCanvas {
        progress,
        ring_color,
        fill_color: rgb(0x8faf9a),
        alpha,
    })
    .width(22.0)
    .height(22.0)
    .into();

    button(canvas_el)
        .width(24.0)
        .height(24.0)
        .padding(1.0)
        .on_press(on_press)
        .style(|_, _| button::Style {
            background: None,
            border: Border::default(),
            ..button::Style::default()
        })
        .into()
}

/// Renders an animated macOS circular bulk-select checkbox (`22×22 px`) with smooth
/// `220 ms` EaseOutCubic fill and progressive checkmark draw-in (zero Unicode `☐` boxes).
pub fn bulk_select_checkbox<'a>(
    key_hash: u64,
    selected: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    static STATES: LazyLock<Mutex<HashMap<u64, (bool, Instant)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    let now = Instant::now();
    let progress = if let Ok(mut map) = STATES.lock() {
        let entry = map.entry(key_hash).or_insert((selected, now - Duration::from_secs(1)));
        if entry.0 != selected {
            entry.0 = selected;
            entry.1 = now;
        }
        let raw = (now.saturating_duration_since(entry.1).as_secs_f32() / 0.22).clamp(0.0, 1.0);
        let inv = 1.0 - raw;
        let eased = 1.0 - inv * inv * inv;
        if selected { eased } else { 1.0 - eased }
    } else if selected {
        1.0
    } else {
        0.0
    };

    let accent = crate::theme::seasonal_accent_color();
    let ring = if selected { accent } else { rgb(0x898d91) };
    let canvas_el: Element<'a, Message> = Canvas::new(CircleCheckboxCanvas {
        progress,
        ring_color: ring,
        fill_color: accent,
        alpha,
    })
    .width(20.0)
    .height(20.0)
    .into();

    button(canvas_el)
        .width(24.0)
        .height(24.0)
        .padding(2.0)
        .on_press(on_press)
        .style(|_, _| button::Style {
            background: None,
            border: Border::default(),
            ..button::Style::default()
        })
        .into()
}

/// Canvas rendering a smooth macOS shimmer skeleton card with a moving light wave.
struct ShimmerSkeletonCanvas {
    phase_offset: f32,
    alpha: f32,
}

impl canvas::Program<Message> for ShimmerSkeletonCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let is_light = crate::theme::is_light();

        // Base skeleton bar colors
        let base_col = if is_light {
            faded(Color::from_rgb8(0x00, 0x00, 0x00), 0.055 * self.alpha)
        } else {
            faded(Color::from_rgb8(0xff, 0xff, 0xff), 0.045 * self.alpha)
        };
        let sub_col = if is_light {
            faded(Color::from_rgb8(0x00, 0x00, 0x00), 0.035 * self.alpha)
        } else {
            faded(Color::from_rgb8(0xff, 0xff, 0xff), 0.028 * self.alpha)
        };

        // Animated sweep position across [ -0.35 .. 1.35 ]
        let t = (crate::theme::frame_time_s() * 0.65 + self.phase_offset).fract();
        let wave_x = (-0.35 + t * 1.70) * w;
        let wave_w = (w * 0.28).max(80.0);

        let bar_h1 = (h * 0.24).clamp(9.0, 13.0);
        let bar_h2 = (h * 0.18).clamp(7.0, 10.0);
        let pad_x = 14.0;
        let y1 = (h * 0.30 - bar_h1 * 0.5).max(8.0);
        let y2 = (y1 + bar_h1 + 8.0).min(h - bar_h2 - 6.0);

        let w1 = (w * 0.42).clamp(70.0, (w - pad_x * 2.0).max(70.0));
        let w2 = (w * 0.26).clamp(48.0, (w - pad_x * 2.0).max(48.0));

        frame.fill(
            &Path::rounded_rectangle(Point::new(pad_x, y1), Size::new(w1, bar_h1), 4.0.into()),
            base_col,
        );
        if h >= 36.0 {
            frame.fill(
                &Path::rounded_rectangle(Point::new(pad_x, y2), Size::new(w2, bar_h2), 4.0.into()),
                sub_col,
            );
        }

        // Right-aligned pill placeholder
        if w >= 220.0 {
            let pill_w = 56.0;
            let pill_h = 18.0;
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(w - pad_x - pill_w, (h - pill_h) * 0.5),
                    Size::new(pill_w, pill_h),
                    9.0.into(),
                ),
                sub_col,
            );
        }

        // Subtle animated highlight band
        let sheen_peak = if is_light { 0.085 } else { 0.055 };
        for step in 0..8 {
            let frac = step as f32 / 7.0;
            let bell = (frac * std::f32::consts::PI).sin();
            let sx = wave_x - wave_w * 0.5 + frac * wave_w;
            let sw = wave_w / 7.0 + 1.0;
            if sx + sw < 0.0 || sx > w {
                continue;
            }
            let x0 = sx.max(0.0);
            let x1 = (sx + sw).min(w);
            if x1 > x0 {
                frame.fill_rectangle(
                    Point::new(x0, 0.0),
                    Size::new(x1 - x0, h),
                    faded(Color::WHITE, sheen_peak * bell * self.alpha),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders `count` stacked macOS shimmer skeleton cards for async loading states.
pub fn shimmer_skeleton_rows<'a>(
    count: usize,
    row_height: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let mut rows = Vec::with_capacity(count);
    for i in 0..count {
        let card = container(
            Canvas::new(ShimmerSkeletonCanvas {
                phase_offset: i as f32 * 0.14,
                alpha,
            })
            .width(Length::Fill)
            .height(row_height),
        )
        .width(Length::Fill)
        .height(row_height)
        .style(crate::components::styles::surface_card_style(alpha));
        rows.push(card.into());
    }
    column(rows).spacing(8.0).width(Length::Fill).into()
}

/// Renders a horizontal row of `cols` shimmer KPI cards for analytics loading states.
pub fn shimmer_kpi_grid<'a>(cols: usize, alpha: f32) -> Element<'a, Message> {
    let cols = cols.max(1);
    let mut cells = Vec::with_capacity(cols);
    for i in 0..cols {
        let card = container(
            Canvas::new(ShimmerSkeletonCanvas {
                phase_offset: i as f32 * 0.12,
                alpha,
            })
            .width(Length::Fill)
            .height(84.0),
        )
        .width(Length::FillPortion(1))
        .height(84.0)
        .style(crate::components::styles::surface_card_style(alpha));
        cells.push(card.into());
    }
    row(cells).spacing(12.0).width(Length::Fill).into()
}

/// Vector artwork category for macOS-style empty state cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EmptyStateKind {
    Tasks,
    Leads,
    Deals,
    Clients,
    Documents,
    Notifications,
    Search,
    Generic,
}

struct EmptyStateGlyph {
    kind: EmptyStateKind,
    color: Color,
}

impl canvas::Program<Message> for EmptyStateGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let s = side / 24.0;
        let ox = (bounds.width - side) * 0.5;
        let oy = (bounds.height - side) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width((1.7 * s).max(1.3))
            .with_line_cap(LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);

        match self.kind {
            EmptyStateKind::Tasks => {
                frame.stroke(&Path::circle(p(12.0, 12.0), 8.5 * s), stroke);
                let chk = Path::new(|b| {
                    b.move_to(p(8.2, 12.4));
                    b.line_to(p(10.8, 15.0));
                    b.line_to(p(16.0, 9.4));
                });
                frame.stroke(&chk, stroke);
            }
            EmptyStateKind::Leads => {
                let funnel = Path::new(|b| {
                    b.move_to(p(4.0, 5.5));
                    b.line_to(p(20.0, 5.5));
                    b.line_to(p(14.0, 12.8));
                    b.line_to(p(14.0, 18.5));
                    b.line_to(p(10.0, 16.5));
                    b.line_to(p(10.0, 12.8));
                    b.close();
                });
                frame.stroke(&funnel, stroke);
            }
            EmptyStateKind::Deals => {
                let bag = Path::rounded_rectangle(
                    p(4.0, 8.0),
                    Size::new(16.0 * s, 11.5 * s),
                    (2.4 * s).into(),
                );
                frame.stroke(&bag, stroke);
                let handle = Path::new(|b| {
                    b.move_to(p(9.0, 8.0));
                    b.line_to(p(9.0, 6.2));
                    b.line_to(p(15.0, 6.2));
                    b.line_to(p(15.0, 8.0));
                });
                frame.stroke(&handle, stroke);
            }
            EmptyStateKind::Clients => {
                frame.stroke(&Path::circle(p(12.0, 8.2), 3.6 * s), stroke);
                let arc = Path::new(|b| {
                    b.move_to(p(5.2, 19.2));
                    b.bezier_curve_to(p(5.8, 14.6), p(18.2, 14.6), p(18.8, 19.2));
                });
                frame.stroke(&arc, stroke);
            }
            EmptyStateKind::Documents => {
                let doc = Path::new(|b| {
                    b.move_to(p(6.5, 4.0));
                    b.line_to(p(14.0, 4.0));
                    b.line_to(p(17.5, 7.5));
                    b.line_to(p(17.5, 20.0));
                    b.line_to(p(6.5, 20.0));
                    b.close();
                });
                frame.stroke(&doc, stroke);
                frame.stroke(&Path::line(p(9.2, 12.0), p(14.8, 12.0)), stroke);
                frame.stroke(&Path::line(p(9.2, 15.5), p(13.2, 15.5)), stroke);
            }
            EmptyStateKind::Notifications => {
                let bell = Path::new(|b| {
                    b.move_to(p(12.0, 4.5));
                    b.bezier_curve_to(p(15.5, 4.5), p(17.5, 7.0), p(17.5, 10.6));
                    b.line_to(p(18.8, 16.5));
                    b.line_to(p(5.2, 16.5));
                    b.line_to(p(6.5, 10.6));
                    b.bezier_curve_to(p(6.5, 7.0), p(8.5, 4.5), p(12.0, 4.5));
                    b.close();
                });
                frame.stroke(&bell, stroke);
                frame.stroke(&Path::line(p(10.0, 19.5), p(14.0, 19.5)), stroke);
            }
            EmptyStateKind::Search => {
                frame.stroke(&Path::circle(p(10.8, 10.8), 5.6 * s), stroke);
                frame.stroke(&Path::line(p(15.0, 15.0), p(19.2, 19.2)), stroke);
            }
            EmptyStateKind::Generic => {
                let tray = Path::new(|b| {
                    b.move_to(p(4.5, 13.0));
                    b.line_to(p(7.2, 6.0));
                    b.line_to(p(16.8, 6.0));
                    b.line_to(p(19.5, 13.0));
                    b.line_to(p(19.5, 18.5));
                    b.line_to(p(4.5, 18.5));
                    b.close();
                });
                frame.stroke(&tray, stroke);
                let dip = Path::new(|b| {
                    b.move_to(p(4.5, 13.0));
                    b.line_to(p(9.2, 13.0));
                    b.line_to(p(10.6, 15.0));
                    b.line_to(p(13.4, 15.0));
                    b.line_to(p(14.8, 13.0));
                    b.line_to(p(19.5, 13.0));
                });
                frame.stroke(&dip, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders a centered macOS-style empty state card with crisp vector artwork,
/// title, optional subtitle, and optional primary CTA button.
pub fn empty_state_card<'a>(
    kind: EmptyStateKind,
    title_key: &'a str,
    subtitle_key: Option<&'a str>,
    cta: Option<(&'a str, Message)>,
    alpha: f32,
) -> Element<'a, Message> {
    let accent = crate::theme::seasonal_accent_color();
    let badge = container(
        Canvas::new(EmptyStateGlyph {
            kind,
            color: faded(accent, alpha),
        })
        .width(24.0)
        .height(24.0),
    )
    .width(48.0)
    .height(48.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.12 * alpha))),
        border: Border {
            color: faded(accent, 0.28 * alpha),
            width: 1.0,
            radius: 24.0.into(),
        },
        ..container::Style::default()
    });

    let mut content: Vec<Element<'a, Message>> = vec![
        badge.into(),
        crate::i18n::text(title_key)
            .font(FONT_SEMIBOLD)
            .size(13.0)
            .color(faded(rgb(0xf0ece8), alpha))
            .into(),
    ];

    if let Some(sub) = subtitle_key {
        content.push(
            crate::i18n::text(sub)
                .font(FONT_LIGHT)
                .size(10.8)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    }

    if let Some((cta_key, msg)) = cta {
        content.push(space().height(4.0).into());
        content.push(
            container(action_button(
                cta_key,
                ButtonKind::Primary,
                34.0,
                false,
                msg,
                alpha,
            ))
            .width(180.0)
            .into(),
        );
    }

    container(
        column(content)
            .spacing(8.0)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
    )
    .padding(Padding {
        top: 28.0,
        bottom: 28.0,
        left: 20.0,
        right: 20.0,
    })
    .width(Length::Fill)
    .align_x(Horizontal::Center)
    .style(crate::components::styles::surface_card_style(alpha))
    .into()
}
