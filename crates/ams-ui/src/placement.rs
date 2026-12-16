//! Window placement that survives a restart. The shell stores the last geometry in AMS's own
//! settings; this module holds the rule that decides what to restore. It is pure so it is tested
//! without a window: a size below the minimum falls back to the default, a size above the screen
//! is cut to it, and a position that would leave the title bar out of reach (a monitor was
//! unplugged) is moved back onto the virtual screen.

/// Window position and size in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// The virtual screen (all monitors) in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Smallest size that is restored; the window's own minimum is smaller (320 px).
pub const MIN_WIDTH: u32 = 640;
pub const MIN_HEIGHT: u32 = 480;
/// Pixels of the title bar that must stay on a screen.
const KEEP_VISIBLE: i32 = 120;

impl Geometry {
    /// The geometry to restore on `screen`, or `None` when the saved one is unusable (the window
    /// then opens at its preferred size).
    pub fn fit(self, screen: Screen) -> Option<Geometry> {
        if screen.width == 0 || screen.height == 0 {
            return None;
        }
        if self.width < MIN_WIDTH || self.height < MIN_HEIGHT {
            return None;
        }
        let width = self.width.min(screen.width);
        let height = self.height.min(screen.height);
        let (sw, sh) = (to_i32(screen.width), to_i32(screen.height));
        let w = to_i32(width);
        let min_x = screen.x - w + KEEP_VISIBLE;
        let max_x = screen.x + sw - KEEP_VISIBLE;
        let min_y = screen.y;
        let max_y = screen.y + sh - KEEP_VISIBLE / 2;
        let x = self.x.clamp(min_x, max_x.max(min_x));
        let y = self.y.clamp(min_y, max_y.max(min_y));
        Some(Geometry {
            x,
            y,
            width,
            height,
            maximized: self.maximized,
        })
    }
}

fn to_i32(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    fn g(x: i32, y: i32, w: u32, h: u32) -> Geometry {
        Geometry {
            x,
            y,
            width: w,
            height: h,
            maximized: false,
        }
    }

    #[test]
    fn a_geometry_on_the_screen_is_kept() {
        assert_eq!(
            g(100, 80, 1280, 800).fit(SCREEN),
            Some(g(100, 80, 1280, 800))
        );
    }

    #[test]
    fn an_unusable_size_means_no_restore() {
        assert_eq!(g(0, 0, 100, 100).fit(SCREEN), None);
        assert_eq!(g(0, 0, 1280, 200).fit(SCREEN), None);
        assert_eq!(g(0, 0, 1280, 800).fit(Screen { width: 0, ..SCREEN }), None);
    }

    #[test]
    fn a_size_above_the_screen_is_cut_to_it() {
        let f = g(0, 0, 5000, 4000).fit(SCREEN).unwrap();
        assert_eq!((f.width, f.height), (1920, 1080));
    }

    #[test]
    fn a_window_left_on_an_unplugged_monitor_comes_back_onto_the_screen() {
        // a second monitor to the right and below was removed
        let f = g(2500, 1500, 1280, 800).fit(SCREEN).unwrap();
        assert!(f.x < 1920 - 100 && f.y < 1080 - 50, "{f:?}");
        // a monitor to the left (negative x) that is gone
        let f = g(-3000, 40, 1280, 800).fit(SCREEN).unwrap();
        assert!(f.x + 1280 >= 100, "{f:?}");
        // the title bar never goes above the screen
        assert_eq!(g(0, -500, 1280, 800).fit(SCREEN).unwrap().y, 0);
    }

    #[test]
    fn a_monitor_to_the_left_is_a_valid_place_when_it_is_part_of_the_screen() {
        let wide = Screen {
            x: -1920,
            y: 0,
            width: 3840,
            height: 1080,
        };
        assert_eq!(
            g(-1800, 50, 1280, 800).fit(wide),
            Some(g(-1800, 50, 1280, 800))
        );
    }

    #[test]
    fn the_maximized_flag_is_carried() {
        let mut x = g(10, 10, 1280, 800);
        x.maximized = true;
        assert!(x.fit(SCREEN).unwrap().maximized);
    }
}
