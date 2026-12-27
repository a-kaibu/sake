//! 矩形の収め方と引き伸ばしの性質。一画素ずつ式を書き下した素直な写しと比べる。

use sake_raster::geom::Size;
use super::{Presented, Window};
use super::{Axis, Span, placed, stretch, takes_rects};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};

/// 面の大きさと画素。
fn surface() -> impl Strategy<Value = ((u32, u32), Vec<u8>)> {
    (1..9u32, 1..9u32).prop_flat_map(|size| (Just(size), vec(any::<u8>(), bytes(size))))
}

/// 面の内外にまたがりうる矩形。
fn rect() -> impl Strategy<Value = [i32; 4]> {
    [-12..20i32, -12..20i32, -12..20i32, -12..20i32]
}

/// 一本の軸の窓の位置 `at` が混ぜる裏の面の位置と重み。歩幅は一つずつ足す。
fn walked(axis: Axis, at: i64) -> (i64, i64) {
    let (length, count) = (i128::from(axis.from.len()), i128::from(axis.to.len()));
    let rounded = |scale: i128| length.saturating_mul(scale).saturating_add(count).checked_div(count.saturating_mul(2)).unwrap();
    let step = rounded(0x2_0000);
    let mut place = i128::from(axis.from.start).saturating_mul(0x1_0000).saturating_add(rounded(0x1_0000)).saturating_sub(0x8000);
    for _ in axis.to.start..at {
        place = place.saturating_add(step);
    }
    (i64::try_from(place >> 16).unwrap(), i64::try_from((place & 0xFFFF).saturating_add(0x80) >> 8).unwrap())
}

/// 窓の画素 (`x`, `y`) の値。
fn expected(from: &[u8], (width, height): (u32, u32), (across, down): (Axis, Axis), x: i64, y: i64) -> [u8; 4] {
    let ((left, along), (top, depth)) = (walked(across, x), walked(down, y));
    let at = |x: i64, y: i64, k: i64| {
        let (x, y) = (x.clamp(0, i64::from(width).saturating_sub(1)), y.clamp(0, i64::from(height).saturating_sub(1)));
        let place = y.saturating_mul(i64::from(width)).saturating_add(x).saturating_mul(4).saturating_add(k);
        i64::from(from[usize::try_from(place).unwrap()])
    };
    let blend = |a: i64, b: i64, weight: i64| a.saturating_mul(256_i64.saturating_sub(weight)).saturating_add(b.saturating_mul(weight)).saturating_add(128) >> 8;
    let (right, under) = (left.saturating_add(1), top.saturating_add(1));
    let channel = |k| u8::try_from(blend(blend(at(left, top, k), at(left, under, k), depth), blend(at(right, top, k), at(right, under, k), depth), along)).unwrap();
    [channel(0), channel(1), channel(2), 0]
}

/// 大きさ (`width`, `height`) の面の byte の数。
fn bytes((width, height): (u32, u32)) -> usize {
    usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap()
}

fn size_of((width, height): (u32, u32)) -> Size<u32> {
    Size { width, height }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn placed_spans_stay_inside(source in option::of(rect()), target in option::of(rect()), surface in (1..16u32, 1..16u32), client in (1..16u32, 1..16u32)) {
        let empty = |rect: Option<[i32; 4]>| rect.is_some_and(|[left, top, right, bottom]| left >= right || top >= bottom);
        let got = placed(Presented { source, target, surface: size_of(surface), client: size_of(client) });
        prop_assert!(got.is_none() || !(empty(source) || empty(target)));
        if let Some((across, down)) = got {
            let inside = |span: Span, limit: u32| 0 <= span.start && span.start < span.end && span.end <= i64::from(limit);
            prop_assert!(inside(across.from, surface.0) && inside(down.from, surface.1));
            prop_assert!(inside(across.to, client.0) && inside(down.to, client.1));
        }
    }

    #[test]
    fn stretch_matches_each_pixel((size, from) in surface(), source in option::of(rect()), target in option::of(rect()), client in (1..16u32, 1..16u32), fill in any::<u8>()) {
        let Some((across, down)) = placed(Presented { source, target, surface: size_of(size), client: size_of(client) }) else { return Ok(()) };
        let mut into = vec![fill; bytes(client)];
        stretch(&from, size_of(size), (across, down), Window { pixels: &mut into, width: client.0 });
        for (at, pixel) in into.as_chunks::<4>().0.iter().enumerate() {
            let (at, wide) = (i64::try_from(at).unwrap(), i64::from(client.0));
            let (x, y) = (at.checked_rem(wide).unwrap(), at.checked_div(wide).unwrap());
            let drawn = (across.to.start..across.to.end).contains(&x) && (down.to.start..down.to.end).contains(&y);
            let value = if drawn { expected(&from, size, (across, down), x, y) } else { [fill; 4] };
            prop_assert_eq!(*pixel, value);
        }
    }

    /// 同じ大きさへは画素がそのまま写る。
    #[test]
    fn same_size_copies((size, from) in surface()) {
        let (across, down) = placed(Presented { source: None, target: None, surface: size_of(size), client: size_of(size) }).unwrap();
        let mut into = vec![0; from.len()];
        stretch(&from, size_of(size), (across, down), Window { pixels: &mut into, width: size.0 });
        let expected: Vec<u8> = from.as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [blue, green, red, 0]).collect();
        prop_assert_eq!(into, expected);
    }
}

/// Windows の記録 (guest/d3d8flip.golden) の、切った矩形。
#[test]
fn clipped_rects_match_windows() {
    let spans = |(across, down): (Axis, Axis)| [[across.from.start, down.from.start, across.from.end, down.from.end], [across.to.start, down.to.start, across.to.end, down.to.end]];
    let got = |source, target| placed(Presented { source, target, surface: size_of((320, 240)), client: size_of((320, 240)) }).map(spans);
    assert_eq!(got(Some([-33, -17, 101, 59]), Some([0, 0, 200, 150])), Some([[0, 0, 101, 59], [49, 33, 200, 150]]));
    assert_eq!(got(Some([400, 0, 500, 100]), None), None);
    assert_eq!(got(None, Some([0, 300, 100, 400])), None);
    assert_eq!(got(Some([-50, -50, 0, 0]), None), None);
    // 窓を先に切るので、裏の面を先に切る場合の 21 ではなく 22 から描く。
    assert_eq!(got(Some([-37, -29, 251, 199]), Some([-19, -41, 300, 260])).map(|[_, [left, ..]]| left), Some(22));
    assert_eq!(got(Some([-1000, 0, 1, 240]), None), Some([[0, 0, 1, 240], [319, 0, 320, 240]]));
}

#[test]
fn only_copies_and_one_discarded_back_take_rects() {
    assert_eq!([1, 2, 3, 4].map(|swap| takes_rects(swap, 1)), [true, false, true, true]);
    assert_eq!([1, 2].map(|swap| takes_rects(swap, 2)), [false, false]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 矩形を使えるのは、写す出し方と、裏の面が一つの DISCARD だけ。
    #[test]
    fn rectangles_need_a_copy_or_one_back_buffer(swap in 1..5u32, backs in 0..4usize) {
        prop_assert_eq!(takes_rects(swap, backs), swap >= 3 || (swap == 1 && backs == 1));
    }
}
