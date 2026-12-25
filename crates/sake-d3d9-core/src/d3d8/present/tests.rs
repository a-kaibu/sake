//! 矩形の収め方と引き伸ばしの性質。一画素ずつ式を書き下した素直な写しと比べる。

use super::{Axis, Span, placed, stretch, takes_rects};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};

/// 面の大きさと画素。
fn surface() -> impl Strategy<Value = ((u32, u32), Vec<u8>)> {
    (1..9u32, 1..9u32).prop_flat_map(|(width, height)| {
        let bytes = usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap();
        (Just((width, height)), vec(any::<u8>(), bytes))
    })
}

/// 面の内外にまたがりうる矩形。
fn rect() -> impl Strategy<Value = [i32; 4]> {
    [-12..20i32, -12..20i32, -12..20i32, -12..20i32]
}

/// 一本の軸の窓の位置 `at` が混ぜる裏の面の位置と重み。歩幅は一つずつ足す。
fn walked(axis: Axis, at: i64) -> (i64, i64) {
    let (length, count) = (axis.from.len(), axis.to.len());
    let step = (length * 0x2_0000 + count) / (2 * count);
    let mut place = axis.from.start * 0x1_0000 + (length * 0x1_0000 + count) / (2 * count) - 0x8000;
    for _ in axis.to.start..at {
        place += step;
    }
    (place.div_euclid(0x1_0000), (place.rem_euclid(0x1_0000) + 0x80) / 0x100)
}

/// 窓の画素 (`x`, `y`) の値。
fn expected(from: &[u8], (width, height): (u32, u32), (across, down): (Axis, Axis), x: i64, y: i64) -> [u8; 4] {
    let ((left, along), (top, depth)) = (walked(across, x), walked(down, y));
    let at = |x: i64, y: i64, k: i64| i64::from(from[usize::try_from((y.clamp(0, i64::from(height) - 1) * i64::from(width) + x.clamp(0, i64::from(width) - 1)) * 4 + k).unwrap()]);
    let blend = |a: i64, b: i64, weight: i64| (a * (256 - weight) + b * weight + 128) / 256;
    let channel = |k| u8::try_from(blend(blend(at(left, top, k), at(left, top + 1, k), depth), blend(at(left + 1, top, k), at(left + 1, top + 1, k), depth), along)).unwrap();
    [channel(0), channel(1), channel(2), 0]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn placed_spans_stay_inside(source in option::of(rect()), target in option::of(rect()), surface in (1..16u32, 1..16u32), client in (1..16u32, 1..16u32)) {
        let empty = |rect: Option<[i32; 4]>| rect.is_some_and(|[left, top, right, bottom]| left >= right || top >= bottom);
        let got = placed(source, target, surface, client);
        prop_assert!(got.is_none() || !(empty(source) || empty(target)));
        if let Some((across, down)) = got {
            let inside = |span: Span, limit: u32| 0 <= span.start && span.start < span.end && span.end <= i64::from(limit);
            prop_assert!(inside(across.from, surface.0) && inside(down.from, surface.1));
            prop_assert!(inside(across.to, client.0) && inside(down.to, client.1));
        }
    }

    #[test]
    fn stretch_matches_each_pixel((size, from) in surface(), source in option::of(rect()), target in option::of(rect()), client in (1..16u32, 1..16u32), fill in any::<u8>()) {
        let Some((across, down)) = placed(source, target, size, client) else { return Ok(()) };
        let mut into = vec![fill; usize::try_from(client.0 * client.1 * 4).unwrap()];
        stretch(&from, size, (across, down), &mut into, client.0);
        for (at, pixel) in into.chunks_exact(4).enumerate() {
            let (x, y) = (i64::try_from(at).unwrap() % i64::from(client.0), i64::try_from(at).unwrap() / i64::from(client.0));
            let drawn = (across.to.start..across.to.end).contains(&x) && (down.to.start..down.to.end).contains(&y);
            let value = if drawn { expected(&from, size, (across, down), x, y) } else { [fill; 4] };
            prop_assert_eq!(pixel, value);
        }
    }

    /// 同じ大きさへは画素がそのまま写る。
    #[test]
    fn same_size_copies((size, from) in surface()) {
        let (across, down) = placed(None, None, size, size).unwrap();
        let mut into = vec![0; from.len()];
        stretch(&from, size, (across, down), &mut into, size.0);
        let expected: Vec<u8> = from.chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 0]).collect();
        prop_assert_eq!(into, expected);
    }
}

/// Windows の記録 (guest/d3d8flip.golden) の、切った矩形。
#[test]
fn clipped_rects_match_windows() {
    let spans = |(across, down): (Axis, Axis)| [[across.from.start, down.from.start, across.from.end, down.from.end], [across.to.start, down.to.start, across.to.end, down.to.end]];
    let got = |source, target| placed(source, target, (320, 240), (320, 240)).map(spans);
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
