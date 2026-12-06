use gpui::{
    Bounds, Context, Div, MouseButton, Pixels, ScrollHandle, Window, canvas, div, fill, point,
    prelude::*, px, rgb, size,
};

use crate::{Workspace, theme::Theme};

struct Thumb {
    start: Pixels,
    length: Pixels,
    travel: Pixels,
    top: Pixels,
    max_scroll: Pixels,
}

impl Thumb {
    fn for_handle(handle: &ScrollHandle) -> Option<Self> {
        let viewport = handle.bounds();
        let max_scroll = handle.max_offset().height;
        let track = viewport.size.height - px(6.);
        if max_scroll <= px(0.) || track <= px(1.) {
            return None;
        }
        let length = (track * (viewport.size.height / (viewport.size.height + max_scroll)))
            .max(px(28.))
            .min(track - px(1.));
        let travel = track - length;
        let top = viewport.top() + px(3.);
        let start = top + travel * (-handle.offset().y / max_scroll).clamp(0., 1.);
        Some(Self {
            start,
            length,
            travel,
            top,
            max_scroll,
        })
    }
    fn scroll_to(&self, handle: &ScrollHandle, y: Pixels, grab: Pixels) {
        let fraction = ((y - self.top - grab) / self.travel).clamp(0., 1.);
        handle.set_offset(point(handle.offset().x, -self.max_scroll * fraction));
    }
}

pub(crate) struct Drag {
    handle: ScrollHandle,
    grab: Pixels,
}

impl Drag {
    pub(crate) fn move_to(&self, y: Pixels, window: &mut Window) {
        if let Some(thumb) = Thumb::for_handle(&self.handle) {
            thumb.scroll_to(&self.handle, y, self.grab);
            window.refresh();
        }
    }
}

pub(crate) fn beside(
    content: impl IntoElement,
    handle: &ScrollHandle,
    id: &'static str,
    theme: Theme,
    cx: &Context<Workspace>,
) -> Div {
    let paint = handle.clone();
    let down = handle.clone();
    let wheel = handle.clone();
    let rail = div()
        .id(id)
        .w(px(14.))
        .flex_shrink_0()
        .cursor_default()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                if let Some(thumb) = Thumb::for_handle(&down) {
                    let y = event.position.y;
                    let grab = if (thumb.start..=thumb.start + thumb.length).contains(&y) {
                        y - thumb.start
                    } else {
                        thumb.length / 2.
                    };
                    thumb.scroll_to(&down, y, grab);
                    view.scroll_drag = Some(Drag {
                        handle: down.clone(),
                        grab,
                    });
                    view.reveal_caret = false;
                    window.refresh();
                    cx.stop_propagation();
                }
            }),
        )
        .on_scroll_wheel(move |event, window, cx| {
            let offset = wheel.offset();
            let dy = event.delta.pixel_delta(window.line_height()).y;
            wheel.set_offset(point(
                offset.x,
                (offset.y + dy).clamp(-wheel.max_offset().height, px(0.)),
            ));
            window.refresh();
            cx.stop_propagation();
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let Some(thumb) = Thumb::for_handle(&paint) {
                        window.paint_quad(fill(bounds, rgb(theme.rail)));
                        let rect = Bounds::new(
                            point(bounds.left() + px(3.), thumb.start),
                            size(bounds.size.width - px(6.), thumb.length),
                        );
                        window.paint_quad(fill(rect, rgb(theme.muted)).corner_radii(px(4.)));
                    }
                },
            )
            .size_full(),
        );
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(content)
        .child(rail)
}
