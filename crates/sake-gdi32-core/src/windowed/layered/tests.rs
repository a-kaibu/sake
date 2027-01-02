//! 重ねるウィンドウの指定と抜く色の性質。

use proptest::prelude::*;
use sake_geom::{Rect, Size};
use sake_host::Output;
use sake_host::screen::{Screen, Viewer};
use sake_winapi::args::Hwnd;

use super::{Blend, LWA_ALPHA, LWA_COLORKEY, overlap, Seen, unkeyed};
use crate::windowed::{Reach, WindowSurfaces};

fn holds(rects: &[Rect<i32>], x: i32, y: i32) -> usize {
    rects.iter().filter(|rect| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom).count()
}

fn blends() -> impl Strategy<Value = Blend> {
    (any::<u32>(), any::<u8>(), 0..4u32).prop_map(|(key, alpha, flags)| Blend { key, alpha, flags })
}

fn rects() -> impl Strategy<Value = Rect<i32>> {
    (0..8i32, 0..8i32, 0..8i32, 0..8i32).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    /// 旗の無い部分は前のまま、旗のある部分は渡した物になる。
    #[test]
    fn only_the_named_parts_change(before in blends(), asked in blends()) {
        let after = before.with(asked);
        let key = asked.flags & LWA_COLORKEY != 0;
        let alpha = asked.flags & LWA_ALPHA != 0;
        prop_assert_eq!((after.flags, after.key, after.alpha), (asked.flags, if key { asked.key } else { before.key }, if alpha { asked.alpha } else { before.alpha }));
        prop_assert_eq!(after.opacity(), if alpha { asked.alpha } else { 255 });
        let bytes = after.key.to_le_bytes();
        prop_assert_eq!(after.keyed(), key.then_some([bytes[2], bytes[1], bytes[0]]));
    }

    /// 長方形は抜く色でない画素をちょうど一度ずつ覆う。
    #[test]
    fn the_rows_cover_exactly_the_pixels_of_other_colors(lines in (1..6usize).prop_flat_map(|width| prop::collection::vec(prop::collection::vec(any::<bool>(), width), 1..6))) {
        let width = lines.first().map_or(0, Vec::len);
        let size = Size { width: u32::try_from(width)?, height: u32::try_from(lines.len())? };
        let pixels: Vec<u8> = lines.iter().flatten().flat_map(|keyed| [u8::from(*keyed), 0, 0, 0]).collect();
        let rows = unkeyed(size, &pixels, [1, 0, 0]);
        for (y, line) in (0..).zip(&lines) {
            for (x, keyed) in (0..).zip(line) {
                prop_assert_eq!(holds(&rows, x, y), usize::from(!keyed));
            }
        }
    }

    /// 重なりは両方に入る点をちょうど覆う。
    #[test]
    fn the_overlap_holds_the_points_of_both(one in rects(), other in rects(), x in 0..16i32, y in 0..16i32) {
        let both = overlap(&[one], &[other]);
        prop_assert_eq!(holds(&both, x, y), usize::from(holds(&[one], x, y) == 1 && holds(&[other], x, y) == 1));
    }

    /// 指定の前は画面に出ず、指定の後は指定の不透明さで出て、戻すと元のまま出る。
    #[test]
    fn a_layered_window_waits_for_its_attributes(asked in blends()) {
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let window = Hwnd(2);
        surfaces.open(window, None, Rect { left: 0, top: 0, right: 2, bottom: 1 }, Reach::Shown);
        surfaces.layer(window, true);
        let drawn = surfaces.draw(window, |pixels| { pixels.fill(9); Ok::<(), ()>(()) });
        prop_assert!(drawn.is_some());
        let mut outputs = Vec::new();
        let mut viewer = Viewer { now: kome::Instant::ZERO, outputs: &mut outputs };
        surfaces.present(&mut viewer, window);
        prop_assert!(viewer.outputs.is_empty());
        prop_assert_eq!(surfaces.layering(window), Seen::Unset);
        surfaces.blend(window, asked);
        prop_assert_eq!(surfaces.layering(window), Seen::Blended(Blend::default().with(asked)));
        surfaces.present(&mut viewer, window);
        let shown = match viewer.outputs.pop() {
            Some(Output::Frame(frame)) => Some(frame.alpha),
            _ => None,
        };
        prop_assert_eq!(shown, Some(Blend::default().with(asked).opacity()));
        surfaces.layer(window, false);
        surfaces.present(&mut viewer, window);
        prop_assert!(matches!(viewer.outputs.pop(), Some(Output::Frame(frame)) if frame.alpha == 255 && frame.shape.is_none()));
        prop_assert_eq!(surfaces.layering(window), Seen::Plain);
    }

    /// 隠した面は不透明さ 0 で見せ直し、戻すと元のまま出る。無いウィンドウは隠せない。
    #[test]
    fn a_veiled_window_is_shown_clear(fill: u8) {
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let window = Hwnd(2);
        surfaces.open(window, None, Rect { left: 0, top: 0, right: 2, bottom: 1 }, Reach::Shown);
        let drawn = surfaces.draw(window, |pixels| { pixels.fill(fill); Ok::<(), ()>(()) });
        prop_assert!(drawn.is_some());
        let mut outputs = Vec::new();
        let mut viewer = Viewer { now: kome::Instant::ZERO, outputs: &mut outputs };
        prop_assert!(!surfaces.veil(Hwnd(4), true));
        for (veiled, want) in [(true, 0), (false, 255)] {
            prop_assert!(surfaces.veil(window, veiled));
            prop_assert!(!surfaces.veil(window, veiled));
            surfaces.present(&mut viewer, window);
            let shown = match viewer.outputs.pop() {
                Some(Output::Frame(frame)) => Some(frame.alpha),
                _ => None,
            };
            prop_assert_eq!(shown, Some(want));
        }
    }
}
