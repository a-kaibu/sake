use super::{Channel, Pair, Place, Share, Veil, Window, asked, mixed, spread};
use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_raster::gdi::region::Area;

fn share() -> impl Strategy<Value = Share> {
    prop_oneof![Just(Share::Half), Just(Share::Quarter)]
}

/// 帯の全ての画素を一つずつ辿る素直な写し。
fn pointwise(veil: &Veil, pixels: &mut [Option<u32>]) {
    let width = veil.size.width;
    let at = |x: i32, y: i32| (0..width).contains(&x).then_some(()).filter(|()| (0..veil.size.height).contains(&y)).map(|()| usize::try_from(y.saturating_mul(width).saturating_add(x)).unwrap());
    let Place { to: Point { x, y }, size: Size { width: w, height: h }, from: Point { x: sx, y: sy } } = veil.place;
    for row in 0..h {
        for column in 0..w {
            let image = at(sx.saturating_add(column), sy.saturating_add(row)).and_then(|at| pixels[at]);
            let slot = at(x.saturating_add(column), y.saturating_add(row));
            if let (Some(image), Some(slot)) = (image, slot) {
                pixels[slot] = pixels[slot].map(|old| mixed(Pair { image, partner: match veil.other { Some(other) => other, None => old } }, veil.channel, veil.share));
            }
        }
    }
}

/// 幅と高さが `range` の中の大きさ。
fn extent(range: core::ops::Range<i32>) -> impl Strategy<Value = Size<i32>> {
    [range.clone(), range].prop_map(Size::from)
}

/// 横と縦が `range` の中の点。
fn point(range: core::ops::Range<i32>) -> impl Strategy<Value = Point<i32>> {
    [range.clone(), range].prop_map(Point::from)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn veiling_matches_the_walk_over_every_asked_pixel(width in 0i32..6, height in 0i32..6, to in point(-7i32..8), from in point(-7i32..8), size in extent(-2i32..9), other in proptest::option::of(any::<u32>()), share in share(), seed in any::<u32>()) {
        let count = u32::try_from(width.saturating_mul(height)).unwrap();
        let mut pixels: Vec<Option<u32>> = (0..count).map(|at| (seed.rotate_left(at) % 7 != 0).then(|| seed.wrapping_mul(at.wrapping_add(3)))).collect();
        let veil = Veil { size: Size { width, height }, place: Place { to, size, from }, other, channel: Channel::Eight, share };
        let mut expected = pixels.clone();
        pointwise(&veil, &mut expected);
        veil.apply(&mut pixels);
        prop_assert_eq!(pixels, expected);
    }

    #[test]
    fn mixing_a_color_with_itself_keeps_full_channels(value in 0u32..0x0100_0000, share in share()) {
        let same = Pair { image: value, partner: value };
        prop_assert_eq!(mixed(same, Channel::Eight, share), value);
        prop_assert_eq!(mixed(same, Channel::Five, Share::Quarter), value & 0x7FFF);
    }

    #[test]
    fn spreading_takes_the_read_pixels_in_row_order(area in (-5i32..5, -5i32..5, -2i32..6, -2i32..6), bounds in (0i64..6, 0i64..6)) {
        let asked = asked(Point { x: area.0, y: area.1 }, Size { width: area.2, height: area.3 });
        let within = asked.intersect(Area { left: 0, top: 0, right: bounds.0, bottom: bounds.1 });
        let cells = (asked.top..asked.bottom).flat_map(|y| (asked.left..asked.right).map(move |x| Point { x, y }));
        let inside: Vec<bool> = cells.map(|at| within.contains(at)).collect();
        let count = u32::try_from(inside.iter().filter(|&&inside| inside).count()).unwrap();
        let pixels = spread(Window { asked, within }, 0..count).unwrap();
        prop_assert_eq!(pixels.iter().map(Option::is_some).collect::<Vec<_>>(), inside);
        prop_assert!(pixels.into_iter().flatten().eq(0..count));
        if count > 0 {
            prop_assert_eq!(spread(Window { asked, within }, 1..count), None);
        }
    }

    #[test]
    fn the_shift_leads_from_the_target_to_the_source(to in point(-9i32..9), from in point(-9i32..9), size in extent(-2i32..9)) {
        let place = Place { to, size, from };
        let (onto, shift) = (place.onto(), place.shift());
        prop_assert_eq!((onto.left.saturating_add(shift.x), onto.top.saturating_add(shift.y)), (i64::from(from.x), i64::from(from.y)));
        prop_assert_eq!((onto.right.saturating_sub(onto.left), onto.bottom.saturating_sub(onto.top)), (i64::from(size.width.max(0)), i64::from(size.height.max(0))));
    }
}
