//! Where the panel goes on the screen. Plain arithmetic, so it can be tested with any layout.

/// A rectangle in the pixels of the screen. `x` and `y` can be negative on a display that
/// is left of or above the main one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.width
    }

    fn bottom(self) -> f64 {
        self.y + self.height
    }

    fn centre(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// What the panel was opened from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// The tray or menu bar icon, in screen pixels.
    Icon(Rect),
    /// The shortcut, or starting Chippy again.
    Centre,
}

/// The display the panel opens on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// The part that the taskbar, menu bar or Dock leave free.
    pub work: Rect,
    /// Screen pixels for each pixel the UI counts in.
    pub scale: f64,
}

/// Sizes in the pixels the UI counts in.
pub const WIDTH: f64 = 360.0;
pub const MAX_HEIGHT: f64 = 460.0;
/// Kept free between the panel and the edge of the screen or the taskbar.
const GAP: f64 = 12.0;
/// How far down the free space above and below the tallest panel begins. Under a half, so
/// the panel sits slightly above the middle.
const ABOVE_MIDDLE: f64 = 0.4;

impl Display {
    /// The tallest the panel may be here, in the UI's pixels.
    pub fn max_height(self) -> f64 {
        (self.work.height / self.scale - 2.0 * GAP).clamp(1.0, MAX_HEIGHT)
    }

    /// Where a panel of this height goes, in screen pixels. It always lies inside `work`,
    /// unless the display is too small to hold it at all.
    pub fn place(self, anchor: Anchor, height: f64) -> Rect {
        let Display { work, scale } = self;
        let gap = GAP * scale;
        let width = (WIDTH * scale).round();
        let height = (height.clamp(1.0, self.max_height()) * scale).round();
        let fit = |wanted: f64, start: f64, room: f64, size: f64| {
            let last = start + room - size - gap;
            // On a display too small for the gap, stay in from the start.
            wanted
                .min(last)
                .max(start + gap.min((room - size).max(0.0)))
        };
        let (x, y) = match anchor {
            Anchor::Centre => {
                let tallest = self.max_height() * scale;
                let top = work.y + (work.height - tallest) * ABOVE_MIDDLE;
                (work.x + (work.width - width) / 2.0, top)
            }
            Anchor::Icon(icon) => {
                let (icon_x, icon_y) = icon.centre();
                let beside = icon_x < work.x || icon_x >= work.right();
                let y = if beside {
                    // The taskbar is at the left or right, so line up with the icon.
                    icon_y - height / 2.0
                } else if icon_y < work.y + work.height / 2.0 {
                    work.y
                } else {
                    work.bottom()
                };
                (icon_x - width / 2.0, y)
            }
        };
        Rect {
            x: fit(x, work.x, work.width, width).round(),
            y: fit(y, work.y, work.height, height).round(),
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn display(work: Rect, scale: f64) -> Display {
        Display { work, scale }
    }

    fn is_inside(panel: Rect, work: Rect) -> bool {
        panel.x >= work.x
            && panel.y >= work.y
            && panel.right() <= work.right()
            && panel.bottom() <= work.bottom()
    }

    #[test]
    fn it_opens_above_a_taskbar_at_the_bottom() {
        // 1920 x 1080 at 100%, with a 48 px taskbar and the icon near the right end.
        let screen = display(rect(0.0, 0.0, 1920.0, 1032.0), 1.0);
        let icon = rect(1700.0, 1044.0, 24.0, 24.0);
        let panel = screen.place(Anchor::Icon(icon), 300.0);
        assert_eq!(panel, rect(1532.0, 720.0, 360.0, 300.0));
        // It grows upwards, so the edge next to the taskbar stays where it is.
        let taller = screen.place(Anchor::Icon(icon), 460.0);
        assert_eq!(taller.bottom(), panel.bottom());
        // An icon at the very end still leaves the gap to the edge of the screen.
        let last = screen.place(Anchor::Icon(rect(1890.0, 1044.0, 24.0, 24.0)), 300.0);
        assert_eq!(last.right(), 1920.0 - 12.0);
    }

    #[test]
    fn it_follows_the_taskbar_to_any_edge() {
        let (width, height) = (1920.0, 1080.0);
        let top = display(rect(0.0, 48.0, width, height - 48.0), 1.0);
        let panel = top.place(Anchor::Icon(rect(1700.0, 12.0, 24.0, 24.0)), 300.0);
        assert_eq!((panel.x, panel.y), (1532.0, 60.0));

        let left = display(rect(62.0, 0.0, width - 62.0, height), 1.0);
        let panel = left.place(Anchor::Icon(rect(19.0, 900.0, 24.0, 24.0)), 300.0);
        assert_eq!((panel.x, panel.y), (74.0, 762.0));

        let right = display(rect(0.0, 0.0, width - 62.0, height), 1.0);
        let panel = right.place(Anchor::Icon(rect(1877.0, 1040.0, 24.0, 24.0)), 300.0);
        assert_eq!((panel.right(), panel.bottom()), (1846.0, 1068.0));
    }

    #[test]
    fn an_icon_among_the_hidden_ones_opens_it_at_the_nearest_edge() {
        // Windows 11 shows hidden icons in a box that floats above the taskbar.
        let screen = display(rect(0.0, 0.0, 1920.0, 1032.0), 1.0);
        let icon = rect(1650.0, 930.0, 40.0, 40.0);
        let panel = screen.place(Anchor::Icon(icon), 300.0);
        assert_eq!(panel.bottom(), 1020.0);
        assert_eq!(panel.x, 1670.0 - 180.0);
    }

    #[test]
    fn the_shortcut_opens_it_slightly_above_the_middle() {
        let screen = display(rect(0.0, 0.0, 1920.0, 1032.0), 1.0);
        let panel = screen.place(Anchor::Centre, 200.0);
        assert_eq!(panel.x, 780.0);
        let (_, middle) = screen.work.centre();
        assert!(
            panel.y + 230.0 < middle,
            "the tallest panel sits above the middle"
        );
        // The top stays put whatever the height, so the list grows downwards.
        assert_eq!(screen.place(Anchor::Centre, 460.0).y, panel.y);
    }

    #[test]
    fn it_keeps_its_size_at_every_scale() {
        for (scale, work) in [
            (1.0, rect(0.0, 0.0, 1920.0, 1032.0)),
            (1.25, rect(0.0, 0.0, 1920.0, 1020.0)),
            (1.5, rect(0.0, 0.0, 2880.0, 1728.0)),
            (2.0, rect(0.0, 0.0, 3840.0, 2064.0)),
        ] {
            let screen = display(work, scale);
            assert_eq!(screen.max_height(), 460.0);
            let icon = rect(work.right() - 200.0, work.bottom() + 10.0, 24.0, 24.0);
            for anchor in [Anchor::Centre, Anchor::Icon(icon)] {
                let panel = screen.place(anchor, 460.0);
                assert_eq!((panel.width, panel.height), (360.0 * scale, 460.0 * scale));
                assert!(is_inside(panel, work), "{scale} {anchor:?}");
            }
        }
    }

    #[test]
    fn it_gets_shorter_on_a_display_that_is_too_small() {
        // 1920 x 1080 at 250% leaves 384 of the UI's pixels above the taskbar.
        let screen = display(rect(0.0, 0.0, 1920.0, 960.0), 2.5);
        assert_eq!(screen.max_height(), 360.0);
        let icon = rect(1700.0, 990.0, 60.0, 60.0);
        for anchor in [Anchor::Centre, Anchor::Icon(icon)] {
            let panel = screen.place(anchor, 460.0);
            assert_eq!(panel.height, 900.0);
            assert!(is_inside(panel, screen.work), "{anchor:?}");
        }
    }

    #[test]
    fn it_opens_on_the_display_it_was_asked_for() {
        // A second display to the left of and above the main one.
        let second = display(rect(-2560.0, -400.0, 2560.0, 1392.0), 1.0);
        let icon = rect(-300.0, 1000.0, 24.0, 24.0);
        for anchor in [Anchor::Centre, Anchor::Icon(icon)] {
            assert!(is_inside(second.place(anchor, 460.0), second.work));
        }
        // An icon on another display cannot pull the panel off this one.
        let far = rect(5000.0, 3000.0, 24.0, 24.0);
        assert!(is_inside(
            second.place(Anchor::Icon(far), 460.0),
            second.work
        ));
    }

    #[test]
    fn it_never_leaves_a_display_that_can_hold_it() {
        for width in [400.0, 800.0, 1366.0, 3840.0] {
            for height in [300.0, 600.0, 768.0, 2160.0] {
                for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
                    let work = rect(-100.0, 50.0, width, height);
                    if width < 360.0 * scale {
                        continue;
                    }
                    let screen = display(work, scale);
                    for icon_x in [-500.0, 0.0, width / 2.0, width + 500.0] {
                        for icon_y in [-500.0, height / 3.0, height, height + 500.0] {
                            let icon = Anchor::Icon(rect(icon_x, icon_y, 24.0, 24.0));
                            for anchor in [Anchor::Centre, icon] {
                                let panel = screen.place(anchor, 460.0);
                                assert!(is_inside(panel, work), "{work:?} {scale} {anchor:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}
