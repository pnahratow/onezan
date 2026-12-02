//! Windows that size themselves to what they show. For a moment after a window opens it asks
//! for the size its content needs, so nothing is cut off or hidden behind a scroll bar, but no
//! bigger than the screen; after that the size is the player's. It may shrink in height to its
//! content, never in width below what it opened with. A window grown past the bottom or right of
//! the screen moves up or left until it fits. Tiling desktops may ignore all this.

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportCommand};

/// How long after opening the window keeps fitting itself: long enough for the desktop to apply
/// the first size and the content to settle, short enough not to fight a resize by hand.
const FITTING: Duration = Duration::from_millis(700);
/// The screen less room for the title bar, a task bar and a border.
const SCREEN_MARGIN: Vec2 = Vec2::new(40.0, 120.0);
/// Room kept free above a window moved up (a bar at the top) and below it (a task bar).
const ROOM_ABOVE: f32 = 30.0;
const ROOM_BELOW: f32 = 60.0;
const MIN_HEIGHT: f32 = 160.0;

#[derive(Default)]
pub struct Fit {
    opened: Option<Instant>,
    /// The size last asked for: the next opening starts there.
    size: Option<Vec2>,
}

impl Fit {
    /// The window opens at the size last fitted, or at `default` the first time.
    pub fn sized(&self, builder: ViewportBuilder, default: [f32; 2]) -> ViewportBuilder {
        builder.with_inner_size(self.size.unwrap_or_else(|| default.into()))
    }

    /// Shows `content` in a scroll area filling the rest of `ui`, and while the window is new,
    /// asks for the size that shows all of it.
    pub fn show<R>(&mut self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        let out = egui::ScrollArea::vertical().auto_shrink(false).show(ui, content);
        let ctx = ui.ctx();
        let (inner, outer, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.monitor_size)
        });
        let Some(inner) = inner else { return out.inner };
        let opened = *self.opened.get_or_insert_with(Instant::now);
        if opened.elapsed() < FITTING {
            let want = fitting(inner.size(), out.inner_rect.size(), out.content_size, monitor);
            let now = inner.size();
            if (want.x - now.x).abs() > 1.0 || (want.y - now.y).abs() > 1.0 {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            }
            if let (Some(outer), Some(monitor)) = (outer, monitor)
                && let Some(to) = on_screen(outer, now, want, monitor)
            {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to));
            }
            self.size = Some(want);
            ctx.request_repaint();
        }
        out.inner
    }

    /// The window closed: the next opening fits again.
    pub const fn closed(&mut self) {
        self.opened = None;
    }
}

/// The window size that shows `content` in full, from the window's size and its scroll area's
/// `view`; within the `monitor`'s size when it is known.
fn fitting(window: Vec2, view: Vec2, content: Vec2, monitor: Option<Vec2>) -> Vec2 {
    let want = Vec2::new(
        (window.x + content.x - view.x).max(window.x),
        (window.y + content.y - view.y).max(MIN_HEIGHT),
    );
    monitor.map_or(want, |m| {
        let room = Vec2::new(m.x - SCREEN_MARGIN.x, m.y - SCREEN_MARGIN.y).max(Vec2::splat(MIN_HEIGHT));
        want.min(room)
    })
}

/// Where a window at `outer` with an inner size of `inner` moves to once it is `want` inside, if
/// it would hang over the bottom or the right of the `monitor`: up or left by that much, not past
/// the top or left. Only for a window on a screen that starts at the top (side by side screens
/// all do): elsewhere where the screen's edges are is not known.
fn on_screen(outer: Rect, inner: Vec2, want: Vec2, monitor: Vec2) -> Option<Pos2> {
    let (left, top) = (outer.left(), outer.top());
    if !(0.0..monitor.y).contains(&top) || left < 0.0 {
        return None;
    }
    let tall = want.y + outer.height() - inner.y;
    let wide = want.x + outer.width() - inner.x;
    let over_y = top + tall - (monitor.y - ROOM_BELOW);
    let screen_left = (left / monitor.x).floor() * monitor.x;
    let over_x = left + wide - (screen_left + monitor.x);
    let to = Pos2::new(
        if over_x > 0.0 {
            (left - over_x).max(screen_left)
        } else {
            left
        },
        if over_y > 0.0 {
            (top - over_y).max(ROOM_ABOVE)
        } else {
            top
        },
    );
    ((to.x - left).abs() > 1.0 || (to.y - top).abs() > 1.0).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_fits_its_content_within_the_screen() {
        let window = Vec2::new(420.0, 560.0);
        // The scroll area is the window less 40 px of header and margins.
        let view = Vec2::new(404.0, 520.0);
        let screen = Some(Vec2::new(1600.0, 900.0));
        // Taller content: the window grows to show it.
        assert_eq!(
            fitting(window, view, Vec2::new(404.0, 700.0), screen),
            Vec2::new(420.0, 740.0)
        );
        // Shorter: it shrinks to it, never narrower.
        assert_eq!(
            fitting(window, view, Vec2::new(404.0, 300.0), screen),
            Vec2::new(420.0, 340.0)
        );
        // A row too wide: it widens.
        assert_eq!(
            fitting(window, view, Vec2::new(500.0, 300.0), screen),
            Vec2::new(516.0, 340.0)
        );
        // Too tall for the screen: as tall as the screen allows, and the rest scrolls.
        assert_eq!(
            fitting(window, view, Vec2::new(404.0, 2000.0), screen),
            Vec2::new(420.0, 780.0)
        );
        // Screen unknown: all of it.
        assert_eq!(
            fitting(window, view, Vec2::new(404.0, 2000.0), None),
            Vec2::new(420.0, 2040.0)
        );
    }

    #[test]
    fn a_grown_window_moves_back_onto_the_screen() {
        let screen = Vec2::new(1600.0, 900.0);
        // Inner 420 x 400 under a 30 px title bar, at 500, 250.
        let outer = Rect::from_min_size(Pos2::new(500.0, 250.0), Vec2::new(420.0, 430.0));
        let inner = Vec2::new(420.0, 400.0);
        // Still fits: stays.
        assert_eq!(on_screen(outer, inner, Vec2::new(420.0, 500.0), screen), None);
        // 750 tall would end at 1030, past 840: up by 190.
        assert_eq!(
            on_screen(outer, inner, Vec2::new(420.0, 750.0), screen),
            Some(Pos2::new(500.0, 60.0))
        );
        // Taller than there is room for: as high as it may go.
        assert_eq!(
            on_screen(outer, inner, Vec2::new(420.0, 850.0), screen),
            Some(Pos2::new(500.0, ROOM_ABOVE))
        );
        // Too wide for where it is: left by the overhang.
        assert_eq!(
            on_screen(outer, inner, Vec2::new(1200.0, 400.0), screen),
            Some(Pos2::new(400.0, 250.0))
        );
        // On the second screen, to the right: its own right edge.
        let second = outer.translate(Vec2::new(1600.0, 0.0));
        assert_eq!(
            on_screen(second, inner, Vec2::new(1200.0, 400.0), screen),
            Some(Pos2::new(2000.0, 250.0))
        );
        // On a screen below this one: left alone.
        let below = outer.translate(Vec2::new(0.0, 900.0));
        assert_eq!(on_screen(below, inner, Vec2::new(420.0, 750.0), screen), None);
    }
}
