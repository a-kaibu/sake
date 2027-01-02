//! 切り落としと引き伸ばしの性質。一画素ずつ式を書き下した素直な写しと比べる。

use proptest::collection::vec;
use proptest::prelude::*;

use super::*;

fn bytes((width, height): (u32, u32)) -> usize {
    usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap()
}

/// 面の大きさと画素。
fn surface() -> impl Strategy<Value = ((u32, u32), Vec<u8>)> {
    (1..9u32, 1..9u32).prop_flat_map(|size| (Just(size), vec(any::<u8>(), bytes(size))))
}

/// 窓の中の区間と、面の近くの区間からなる一本の軸。
fn axis(client: u32) -> impl Strategy<Value = Axis> {
    (-3..12i64, 1..20i64, 0..i64::from(client), 0..i64::from(client)).prop_map(|(start, length, a, b)| Axis {
        from: Span { start, end: start.saturating_add(length) },
        to: Span { start: a.min(b), end: a.max(b).saturating_add(1) },
    })
}

/// 一本の軸の窓の位置 `at` が混ぜる裏の面の位置と重みと、最も近い位置。歩幅は一つずつ足す。
fn walked(axis: Axis, at: i64) -> (i64, i64, i64) {
    let (length, count) = (i128::from(axis.from.len()), i128::from(axis.to.len()));
    let rounded = |scale: i128| length.saturating_mul(scale).saturating_add(count).checked_div(count.saturating_mul(2)).unwrap();
    let step = rounded(0x2_0000);
    let mut place = i128::from(axis.from.start).saturating_mul(0x1_0000).saturating_add(rounded(0x1_0000)).saturating_sub(0x8000);
    for _ in axis.to.start..at {
        place = place.saturating_add(step);
    }
    let whole = |value: i128| i64::try_from(value >> 16).unwrap();
    (whole(place), i64::try_from((place & 0xFFFF).saturating_add(0x80) >> 8).unwrap(), whole(place.saturating_add(0x8000)))
}

/// 窓の画素 (`x`, `y`) の値。写さない画素なら `None`。
fn expected(part: &Part, x: i64, y: i64) -> Option<[u8; 4]> {
    let (across, down) = (part.across, part.down);
    if !((across.to.start..across.to.end).contains(&x) && (down.to.start..down.to.end).contains(&y)) {
        return None;
    }
    let ((left, along, near_x), (top, depth, near_y)) = (walked(across, x), walked(down, y));
    if let Covered::Within(rects) = &part.covered {
        let inside = |rect: &[i32; 4]| (i64::from(rect[0])..i64::from(rect[2])).contains(&near_x) && (i64::from(rect[1])..i64::from(rect[3])).contains(&near_y);
        if !rects.iter().any(inside) {
            return None;
        }
    }
    let at = |x: i64, y: i64, k: i64| {
        let (x, y) = (x.clamp(0, i64::from(part.surface.width).saturating_sub(1)), y.clamp(0, i64::from(part.surface.height).saturating_sub(1)));
        let place = y.saturating_mul(i64::from(part.surface.width)).saturating_add(x).saturating_mul(4).saturating_add(k);
        i64::from(part.pixels[usize::try_from(place).unwrap()])
    };
    let blend = |a: i64, b: i64, weight: i64| a.saturating_mul(256_i64.saturating_sub(weight)).saturating_add(b.saturating_mul(weight)).saturating_add(128) >> 8;
    let (right, under) = (left.saturating_add(1), top.saturating_add(1));
    let channel = |k| u8::try_from(blend(blend(at(left, top, k), at(left, under, k), depth), blend(at(right, top, k), at(right, under, k), depth), along)).unwrap();
    Some([channel(0), channel(1), channel(2), 0])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn paint_matches_each_pixel(((width, height), pixels) in surface(), client in (1..16u32, 1..16u32), seed in (axis(16), axis(16)), rects in proptest::option::of(vec([-3..10i32, -3..10i32, -3..10i32, -3..10i32], 0..3)), fill in any::<u8>()) {
        let within = |mut axis: Axis, limit: u32| {
            axis.to.end = axis.to.end.min(i64::from(limit));
            axis.to.start = axis.to.start.min(axis.to.end.saturating_sub(1));
            axis
        };
        let (across, down) = (within(seed.0, client.0), within(seed.1, client.1));
        let covered = rects.map_or(Covered::All, Covered::Within);
        let part = Part { pixels, surface: Size { width, height }, across, down, width: client.0, covered };
        let mut into = vec![fill; bytes(client)];
        part.paint(&mut into);
        for (at, pixel) in into.as_chunks::<4>().0.iter().enumerate() {
            let (at, wide) = (i64::try_from(at).unwrap(), i64::from(client.0));
            let (x, y) = (at.checked_rem(wide).unwrap(), at.checked_div(wide).unwrap());
            prop_assert_eq!(*pixel, expected(&part, x, y).unwrap_or([fill; 4]));
        }
    }

    /// 同じ大きさへは画素がそのまま写る。
    #[test]
    fn same_size_copies(((width, height), pixels) in surface()) {
        let size = Size { width, height };
        let (across, down) = Presented { source: None, target: None, surface: size, client: size }.axes();
        let mut into = vec![0; pixels.len()];
        let expected: Vec<u8> = pixels.as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [blue, green, red, 0]).collect();
        Part { pixels, surface: size, across, down, width, covered: Covered::All }.paint(&mut into);
        prop_assert_eq!(into, expected);
    }

    #[test]
    fn only_a_given_rectangle_is_read(at in 0u32..3, words in any::<[u32; 4]>()) {
        let got: Result<_, ()> = rectangle(Va::new(at), |_| Ok(words));
        prop_assert_eq!(got, Ok((at != 0).then(|| words.map(u32::cast_signed))));
    }

    /// 切った区間は [0, limit) の中。相手の端は、切った割合だけ動いた位置を、指した丸め方で丸めた値。
    #[test]
    fn clipped_ends_follow_the_ratio(start in -20..20i64, length in 1..20i64, other in -20..20i64, partner in 1..20i64, limit in 1..20i64) {
        let held = Span { start, end: start.saturating_add(length) };
        let moving = Span { start: other, end: other.saturating_add(partner) };
        let ratio = |cut: i64| (f64::from(i32::try_from(cut.saturating_mul(partner)).unwrap())) / f64::from(i32::try_from(length).unwrap());
        let exact = |value: i64| f64::from(i32::try_from(value).unwrap());
        let low = start.saturating_neg().clamp(0, length);
        let high = held.end.saturating_sub(limit).clamp(0, length);
        for rounding in [Rounding::Amount, Rounding::Position] {
            let Some((cut, moved)) = clip(held, moving, limit, rounding) else { continue };
            prop_assert!(0 <= cut.start && cut.start < cut.end && cut.end <= limit);
            let (first, last) = match rounding {
                Rounding::Amount => (exact(moving.start) + ratio(low).floor(), exact(moving.end) - ratio(high).floor()),
                Rounding::Position => {
                    let outward = |at: f64| if at < 0.0 { at.floor() } else { at.ceil() };
                    let first = if low == 0 { exact(moving.start) } else { outward(exact(moving.start) + ratio(low)) };
                    let last = if high == 0 { exact(moving.end) } else { outward(exact(moving.end) - ratio(high)) };
                    (first, last)
                }
            };
            prop_assert_eq!((exact(moved.start), exact(moved.end)), (first, last));
        }
    }
}
