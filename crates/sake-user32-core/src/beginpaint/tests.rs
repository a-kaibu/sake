use proptest::prelude::*;
use sake_gdi32_core::surface::Area;
use sake_geom::{Point, Size};
use sake_winapi::portable::Portable;
use sake_winapi::word::Word;

use super::*;
use crate::testing::{any_rect, thread_of, visible_window};

const HWND: Hwnd = Hwnd(0x10);

fn area(left: i64, top: i64, width: i64, height: i64) -> Area {
    Area::at(Point { x: left, y: top }, Size { width, height })
}

proptest! {
    #[test]
    fn the_paint_struct_head_lays_out_its_fields(dc: u32, left_over: bool, rect in any_rect()) {
        let erased = if left_over { Erased::Left } else { Erased::Done };
        let bytes = head(dc, erased, rect);
        let words: Vec<[u8; 4]> = bytes.as_chunks::<4>().0.to_vec();
        let sides = [rect.left, rect.top, rect.right, rect.bottom].map(i32::to_le_bytes);
        let expected = [[dc.to_le_bytes(), u32::from(left_over).to_le_bytes()].as_slice(), &sides, &[[0; 4]; 2]].concat();
        prop_assert_eq!(words, expected);
    }

    #[test]
    fn the_paint_rectangle_bounds_every_part(parts in proptest::collection::vec((-9i64..9, -9i64..9, 1i64..5, 1i64..5), 0..4)) {
        let region = parts.iter().fold(Region::rect(area(0, 0, 0, 0)), |mut all, &(x, y, w, h)| {
            all.add(area(x, y, w, h));
            all
        });
        let expected = parts.iter().fold(None, |all: Option<(i64, i64, i64, i64)>, &(x, y, w, h)| {
            let one = (x, y, x.saturating_add(w), y.saturating_add(h));
            Some(all.map_or(one, |a| (a.0.min(one.0), a.1.min(one.1), a.2.max(one.2), a.3.max(one.3))))
        });
        let rect = paint_rect(&region);
        let expected = expected.unwrap_or((0, 0, 0, 0));
        prop_assert_eq!((i64::from(rect.left), i64::from(rect.top), i64::from(rect.right), i64::from(rect.bottom)), expected);
    }

    #[test]
    fn the_update_is_taken_once_and_children_are_left_out(width in 1i32..9, height in 1i32..9, erase: bool) {
        let windows = visible_window(HWND, Point { x: width, y: height });
        let mut paints = Paints::default();
        paints.open(HWND);
        let paint = paints.get_mut(HWND).unwrap();
        paint.update.replace(Region::rect(area(0, 0, i64::from(width), i64::from(height))));
        paint.erase = erase;
        let out = PaintStructAt::from_slot(0x1000, Word::Narrow).unwrap();
        let begun = |paints: &mut Paints| BeginPaint::start(Beginning { windows: &windows, paints, thread: thread_of(1) }, (HWND, out));
        let Ok(Step::Ask(first, ())) = begun(&mut paints) else { panic!("頼まない") };
        prop_assert_eq!(first.erase, if erase { Erasing::Send } else { Erasing::Skip });
        prop_assert!(!first.update.is_empty());
        let Ok(Step::Ask(second, ())) = begun(&mut paints) else { panic!("頼まない") };
        prop_assert!(second.update.is_empty());
        let other = BeginPaint::start(Beginning { windows: &windows, paints: &mut paints, thread: thread_of(2) }, (HWND, out)).is_err();
        prop_assert!(other);
    }
}
