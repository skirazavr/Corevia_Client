//! Animated two-column masonry grid with direct drag-and-drop reordering.
//!
//! Packs child cards into balanced columns without vertical gaps and animates
//! every card smoothly between layout positions during and after dragging.

use corevia_core::dashboard_layout::DashboardWidget;
use iced::advanced::layout;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell};
use iced::mouse;
use iced::window;
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};
use std::time::{Duration, Instant};

const WIDGET_COUNT: usize = 6;
const DRAG_THRESHOLD_PX: f32 = 5.0;
const REORDER_DEBOUNCE_MS: u64 = 90;

struct PendingDrag {
    id: DashboardWidget,
    press_cursor: Point,
    grab_offset: Vector,
}

struct ActiveDrag {
    id: DashboardWidget,
    grab_offset: Vector,
    cursor: Point,
}

#[derive(Default)]
struct MasonryState {
    current_pos: [Option<Point>; WIDGET_COUNT],
    last_frame: Option<Instant>,
    pending: Option<PendingDrag>,
    active: Option<ActiveDrag>,
    last_reorder_at: Option<Instant>,
}

/// Interactive masonry container supporting gapless two-column packing and
/// spring-interpolated drag-and-drop reordering.
pub struct MasonryGrid<'a, M> {
    ids: Vec<DashboardWidget>,
    children: Vec<Element<'a, M>>,
    two_col: bool,
    col_gap: f32,
    row_gap: f32,
    on_reorder: Box<dyn Fn(DashboardWidget, DashboardWidget) -> M + 'a>,
    on_commit: Box<dyn Fn() -> M + 'a>,
}

impl<'a, M: 'a> MasonryGrid<'a, M> {
    /// Creates a new `MasonryGrid` from `(id, element)` pairs.
    pub fn new(
        items: Vec<(DashboardWidget, Element<'a, M>)>,
        two_col: bool,
        col_gap: f32,
        row_gap: f32,
        on_reorder: impl Fn(DashboardWidget, DashboardWidget) -> M + 'a,
        on_commit: impl Fn() -> M + 'a,
    ) -> Self {
        let mut ids = Vec::with_capacity(items.len());
        let mut children = Vec::with_capacity(items.len());
        for (id, el) in items {
            ids.push(id);
            children.push(el);
        }
        Self {
            ids,
            children,
            two_col,
            col_gap,
            row_gap,
            on_reorder: Box::new(on_reorder),
            on_commit: Box::new(on_commit),
        }
    }
}

impl<'a, M: 'a> From<MasonryGrid<'a, M>> for Element<'a, M> {
    fn from(grid: MasonryGrid<'a, M>) -> Self {
        Element::new(grid)
    }
}

fn lerp_point(a: Point, b: Point, t: f32) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn dist(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

impl<'a, M> Widget<M, iced::Theme, iced::Renderer> for MasonryGrid<'a, M> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<MasonryState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(MasonryState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max_w = limits.max().width;
        let col_w = if self.two_col {
            ((max_w - self.col_gap) * 0.5).max(280.0)
        } else {
            max_w
        };
        let child_limits = layout::Limits::new(
            Size::new(col_w, 0.0),
            Size::new(col_w, f32::INFINITY),
        );

        let mut nodes = Vec::with_capacity(self.children.len());
        let mut left_y = 0.0_f32;
        let mut right_y = 0.0_f32;

        for (child, child_tree) in self.children.iter_mut().zip(tree.children.iter_mut()) {
            let node = child.as_widget_mut().layout(child_tree, renderer, &child_limits);
            let h = node.size().height;

            let (x, y) = if self.two_col {
                if left_y <= right_y {
                    let y = left_y;
                    left_y += h + self.row_gap;
                    (0.0, y)
                } else {
                    let y = right_y;
                    right_y += h + self.row_gap;
                    (col_w + self.col_gap, y)
                }
            } else {
                let y = left_y;
                left_y += h + self.row_gap;
                (0.0, y)
            };

            nodes.push(node.move_to(Point::new(x, y)));
        }

        let total_h = if self.two_col {
            left_y.max(right_y)
        } else {
            left_y
        }
        .sub_gap(self.row_gap);

        layout::Node::with_children(Size::new(max_w, total_h), nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let origin = layout.bounds().position();
        let state = tree.state.downcast_mut::<MasonryState>();

        // 1. Frame animation step: smoothly glide every card toward its target slot.
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let dt = state
                .last_frame
                .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                .unwrap_or(1.0 / 60.0)
                .clamp(0.001, 0.05);
            state.last_frame = Some(*now);

            let glide_t = 1.0 - (-dt * 18.0).exp();
            let drag_t = 1.0 - (-dt * 30.0).exp();
            let mut animating = false;

            for (i, child_layout) in layout.children().enumerate() {
                let Some(&id) = self.ids.get(i) else {
                    continue;
                };
                let idx = id.index();
                let b = child_layout.bounds();
                let target_local = Point::new(b.x - origin.x, b.y - origin.y);

                let desired = if let Some(active) = state.active.as_ref().filter(|a| a.id == id) {
                    Point::new(
                        active.cursor.x - origin.x - active.grab_offset.x,
                        active.cursor.y - origin.y - active.grab_offset.y,
                    )
                } else {
                    target_local
                };

                let cur = state.current_pos[idx].unwrap_or(target_local);
                let step_t = if state.active.as_ref().is_some_and(|a| a.id == id) {
                    drag_t
                } else {
                    glide_t
                };

                if dist(cur, desired) > 0.35 {
                    state.current_pos[idx] = Some(lerp_point(cur, desired, step_t));
                    animating = true;
                } else {
                    state.current_pos[idx] = Some(desired);
                }
            }

            if animating || state.active.is_some() {
                shell.request_redraw();
            } else {
                state.last_frame = None;
            }
        }

        // 2. While actively dragging, intercept cursor motion & release so inner
        //    buttons do not fire stray clicks.
        if state.active.is_some() {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    let mut reorder_msg = None;
                    if let Some(active) = state.active.as_mut() {
                        active.cursor = *position;
                        let dragged_id = active.id;
                        let dragged_size = self
                            .ids
                            .iter()
                            .position(|w| *w == dragged_id)
                            .and_then(|i| layout.children().nth(i))
                            .map(|l| l.bounds().size())
                            .unwrap_or(Size::new(320.0, 200.0));

                        let center = Point::new(
                            position.x - active.grab_offset.x + dragged_size.width * 0.5,
                            position.y - active.grab_offset.y + dragged_size.height * 0.5,
                        );

                        let can_swap = state.last_reorder_at.is_none_or(|t| {
                            t.elapsed() >= Duration::from_millis(REORDER_DEBOUNCE_MS)
                        });

                        if can_swap {
                            for (i, child_layout) in layout.children().enumerate() {
                                let Some(&target_id) = self.ids.get(i) else {
                                    continue;
                                };
                                if target_id != dragged_id && child_layout.bounds().contains(center)
                                {
                                    state.last_reorder_at = Some(Instant::now());
                                    reorder_msg = Some((self.on_reorder)(dragged_id, target_id));
                                    break;
                                }
                            }
                        }
                    }
                    if let Some(msg) = reorder_msg {
                        shell.publish(msg);
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    state.pending = None;
                    if state.active.take().is_some() {
                        shell.publish((self.on_commit)());
                        shell.request_redraw();
                        shell.capture_event();
                    }
                    return;
                }
                _ => {}
            }
        }

        // 3. Upgrade pending press to active drag once cursor exceeds threshold.
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event
            && let Some(pending) = state.pending.as_ref()
            && dist(pending.press_cursor, *position) >= DRAG_THRESHOLD_PX
        {
            let p = state.pending.take().unwrap();
            state.active = Some(ActiveDrag {
                id: p.id,
                grab_offset: p.grab_offset,
                cursor: *position,
            });
            state.last_frame = Some(Instant::now());
            shell.request_redraw();
            shell.capture_event();
            return;
        }

        if let Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) = event {
            state.pending = None;
        }

        // 4. Forward events to children first so buttons and clickable rows work normally.
        for ((child, child_tree), child_layout) in self
            .children
            .iter_mut()
            .zip(tree.children.iter_mut())
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                child_tree,
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        // 5. If left-click was not consumed by an inner button/row, arm a drag on the card.
        if !shell.is_event_captured()
            && let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(pos) = cursor.position()
        {
            for (i, child_layout) in layout.children().enumerate() {
                let bounds = child_layout.bounds();
                if bounds.contains(pos)
                    && let Some(&id) = self.ids.get(i)
                {
                    let idx = id.index();
                    let local_pos = state.current_pos[idx]
                        .unwrap_or_else(|| Point::new(bounds.x - origin.x, bounds.y - origin.y));
                    let visual_top_left = Point::new(origin.x + local_pos.x, origin.y + local_pos.y);
                    state.pending = Some(PendingDrag {
                        id,
                        press_cursor: pos,
                        grab_offset: Vector::new(
                            pos.x - visual_top_left.x,
                            pos.y - visual_top_left.y,
                        ),
                    });
                    shell.capture_event();
                    break;
                }
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<MasonryState>();
        if state.active.is_some() {
            return mouse::Interaction::Grabbing;
        }
        for ((child, child_tree), child_layout) in self
            .children
            .iter()
            .zip(tree.children.iter())
            .zip(layout.children())
        {
            let interaction = child.as_widget().mouse_interaction(
                child_tree,
                child_layout,
                cursor,
                viewport,
                renderer,
            );
            if interaction != mouse::Interaction::None {
                return interaction;
            }
        }
        mouse::Interaction::None
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let origin = layout.bounds().position();
        let state = tree.state.downcast_ref::<MasonryState>();
        let active_id = state.active.as_ref().map(|a| a.id);
        let child_cursor = if active_id.is_some() {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };

        let mut dragged_entry: Option<(usize, Layout<'_>, Vector)> = None;

        for (i, child_layout) in layout.children().enumerate() {
            let Some(&id) = self.ids.get(i) else {
                continue;
            };
            let b = child_layout.bounds();
            let target_local = Point::new(b.x - origin.x, b.y - origin.y);
            let cur_local = state.current_pos[id.index()].unwrap_or(target_local);
            let delta = Vector::new(cur_local.x - target_local.x, cur_local.y - target_local.y);

            if active_id == Some(id) {
                dragged_entry = Some((i, child_layout, delta));
                continue;
            }

            if delta.x.abs() > 0.05 || delta.y.abs() > 0.05 {
                iced::advanced::Renderer::with_translation(renderer, delta, |renderer| {
                    self.children[i].as_widget().draw(
                        &tree.children[i],
                        renderer,
                        theme,
                        style,
                        child_layout,
                        child_cursor,
                        viewport,
                    );
                });
            } else {
                self.children[i].as_widget().draw(
                    &tree.children[i],
                    renderer,
                    theme,
                    style,
                    child_layout,
                    child_cursor,
                    viewport,
                );
            }
        }

        // Draw the actively dragged card on a top layer so it floats above siblings.
        if let Some((i, child_layout, delta)) = dragged_entry {
            iced::advanced::Renderer::with_layer(renderer, *viewport, |renderer| {
                iced::advanced::Renderer::with_translation(renderer, delta, |renderer| {
                    self.children[i].as_widget().draw(
                        &tree.children[i],
                        renderer,
                        theme,
                        style,
                        child_layout,
                        mouse::Cursor::Unavailable,
                        viewport,
                    );
                });
            });
        }
    }
}

trait SubGap {
    fn sub_gap(self, gap: f32) -> f32;
}

impl SubGap for f32 {
    fn sub_gap(self, gap: f32) -> f32 {
        if self > gap {
            self - gap
        } else {
            self.max(0.0)
        }
    }
}
