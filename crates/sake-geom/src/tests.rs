//! 長方形と点の性質。小さな長方形は、含む画素の集まりを一つずつ数えて比べる。整数の端では、広い整数で計算した値と比べる。

use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use crate::{Point, Rect, Size, edge};

const COORDS: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

/// 各軸に i32 の両端・-1・0・1 を取る 25 点を一度ずつ返す。
fn points() -> impl Iterator<Item = Point<i32>> {
    COORDS.into_iter().flat_map(|x| COORDS.into_iter().map(move |y| Point { x, y }))
}

/// 25 点から独立に選んだ対角二点を、順序と逆転を保って一度ずつ返す。
fn rectangles() -> impl Iterator<Item = Rect<i32>> {
    points().flat_map(|a| points().map(move |b| Rect { left: a.x, top: a.y, right: b.x, bottom: b.y }))
}

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
fn shifted(value: i32, delta: i64) -> i32 {
    let [a, b, c, d, ..] = i64::from(value).saturating_add(delta).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

#[test]
fn exhaustive_client_coordinates() {
    for origin in points() {
        let client = Rect { left: origin.x, top: origin.y, ..Rect::default() };
        let (dx, dy) = (i64::from(origin.x), i64::from(origin.y));
        for pt in points() {
            let screen = client.to_screen(pt);
            assert_eq!(screen, Point { x: shifted(pt.x, dx), y: shifted(pt.y, dy) });
            assert_eq!(client.to_client(pt), Point { x: shifted(pt.x, dx.saturating_neg()), y: shifted(pt.y, dy.saturating_neg()) });
            assert_eq!(client.to_client(screen), pt);
        }
    }
}

#[test]
fn exhaustive_rect_geometry() {
    for rect in rectangles() {
        let Rect { left, top, right, bottom } = rect;
        let width = left.abs_diff(left.max(right));
        let height = top.abs_diff(top.max(bottom));
        assert_eq!(rect.size(), (width, height));
        for pt in points() {
            let x = i64::from(pt.x).saturating_sub(i64::from(left));
            let y = i64::from(pt.y).saturating_sub(i64::from(top));
            assert_eq!(rect.contains(pt), (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y));
        }
    }
}

/// 各バイト位置に 0 から 255 を一つずつ立て、同じ位置へ戻るだけでなく各辺の値も確認する。
#[test]
fn exhaustive_rect_byte_positions() {
    for index in 0usize..16 {
        for byte in 0..=u8::MAX {
            let mut bytes = [0u8; 16];
            bytes[index] = byte;
            let mut words = [0i32; 4];
            let shift = u32::try_from(index % 4).unwrap().wrapping_mul(8);
            words[index / 4] = i32::from(byte).wrapping_shl(shift);
            let [left, top, right, bottom] = words;
            let rect = Rect { left, top, right, bottom };
            assert_eq!(Rect::from_bytes(bytes), rect);
            assert_eq!(rect.bytes(), bytes);
        }
    }
}

/// 小さな長方形 (空と裏返しも)。
fn small() -> impl Strategy<Value = Rect<i64>> {
    (-4..8i64, -4..8i64, -4..8i64, -4..8i64).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

/// 小さな長方形の周りの全ての画素。
fn around() -> impl Iterator<Item = Point<i64>> {
    (-6..10).flat_map(|y| (-6..10).map(move |x| Point { x, y }))
}

/// 辺の定義どおりに一つずつ数えた、長方形の画素 (行の順)。
fn pixels(rect: Rect<i64>) -> Vec<(i64, i64)> {
    around().filter(|at| (rect.left..rect.right).contains(&at.x) && (rect.top..rect.bottom).contains(&at.y)).map(|at| (at.x, at.y)).collect()
}

/// 端と小さな数の混ざる座標。
fn edgy() -> impl Strategy<Value = i32> {
    prop_oneof![any::<i32>(), -9..9i32, 0x7FFF_FFFC..=i32::MAX, i32::MIN..=-0x7FFF_FFFD]
}

/// [`edgy`] の座標の長方形。
fn wide() -> impl Strategy<Value = Rect<i32>> {
    (edgy(), edgy(), edgy(), edgy()).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

/// [`edgy`] の座標の点。
fn point() -> impl Strategy<Value = Point<i32>> {
    (edgy(), edgy()).prop_map(|(x, y)| Point { x, y })
}

/// 四辺を左・上・右・下の順に、広い整数で。
fn sides(rect: Rect<i32>) -> [i64; 4] {
    [rect.left, rect.top, rect.right, rect.bottom].map(i64::from)
}

/// 四辺を `by` だけ動かした、広い整数の値。
fn carried(rect: Rect<i32>, by: Point<i32>) -> [i64; 4] {
    let [left, top, right, bottom] = sides(rect);
    [left.saturating_add(by.x.into()), top.saturating_add(by.y.into()), right.saturating_add(by.x.into()), bottom.saturating_add(by.y.into())]
}

/// 広い整数の値を 32 ビットで回したもの。
fn low(value: i64) -> i32 {
    i32::from_le_bytes(core::array::from_fn(|at| value.to_le_bytes()[at]))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 含む・空・重なりは、画素の集まりの所属・空・積と同じ。
    #[test]
    fn a_rectangle_is_the_set_of_its_pixels(a in small(), b in small()) {
        let (left, right) = (pixels(a), pixels(b));
        for at in around() {
            prop_assert_eq!(a.contains(at), left.contains(&(at.x, at.y)));
        }
        prop_assert_eq!(a.is_empty(), left.is_empty());
        let both: Vec<_> = left.into_iter().filter(|at| right.contains(at)).collect();
        prop_assert_eq!(pixels(a.intersect(b)), both.clone());
        prop_assert_eq!(a.overlap(b).map(pixels), (!both.is_empty()).then_some(both));
    }

    /// 切り抜いた残りは、画素の集まりの差を、重ならない四つまでの長方形に分けたもの。
    #[test]
    fn what_is_left_after_a_cut_is_the_difference_in_disjoint_pieces(whole in small(), cut in small()) {
        let removed = pixels(cut);
        let mut wanted: Vec<_> = pixels(whole).into_iter().filter(|at| !removed.contains(at)).collect();
        wanted.sort_unstable();
        for pieces in [whole.pieces(cut).to_vec(), whole.subtract(cut)] {
            // 重なる画素があれば二度出るので、数も合わなくなる。
            let mut joined: Vec<_> = pieces.into_iter().flat_map(pixels).collect();
            joined.sort_unstable();
            prop_assert_eq!(&joined, &wanted);
        }
        prop_assert!(whole.subtract(cut).iter().all(|piece| !piece.is_empty()));
    }

    /// 画素の列は、上の行から、行の中は左から、全ての画素を一度ずつ。辺の長さの積と同じ数。
    #[test]
    fn places_go_row_by_row(left in 0..9u32, top in 0..9u32, right in 0..9u32, bottom in 0..9u32) {
        let rect = Rect { left, top, right, bottom };
        let places: Vec<_> = rect.places().collect();
        let wanted: Vec<_> = (0..9).flat_map(|y| (0..9).map(move |x| (x, y))).filter(|(x, y)| left <= *x && *x < right && top <= *y && *y < bottom).collect();
        prop_assert_eq!(places, wanted);
        let Size { width, height } = rect.sides();
        prop_assert_eq!(rect.places().count(), usize::try_from(width.saturating_mul(height)).unwrap());
    }

    /// 16 バイトは四辺の 32 ビットの列で、読み直すと元に戻る。
    #[test]
    fn the_bytes_are_the_four_sides_in_order(rect in wide(), bytes in any::<[u8; 16]>()) {
        let joined: Vec<u8> = [rect.left, rect.top, rect.right, rect.bottom].into_iter().flat_map(i32::to_le_bytes).collect();
        prop_assert_eq!(rect.bytes().to_vec(), joined);
        prop_assert_eq!(Rect::from_bytes(rect.bytes()), rect);
        prop_assert_eq!(Rect::from_bytes(bytes).bytes(), bytes);
    }

    /// 幅と高さは広い整数の差。裏返しは 0 (か無し)。
    #[test]
    fn lengths_are_the_wide_differences(rect in wide()) {
        let [left, top, right, bottom] = sides(rect);
        let (width, height) = (u32::try_from(right.saturating_sub(left).max(0)).unwrap(), u32::try_from(bottom.saturating_sub(top).max(0)).unwrap());
        prop_assert_eq!(rect.size(), (width, height));
        prop_assert_eq!(rect.width(), Some(width).filter(|width| *width != 0));
        prop_assert_eq!(rect.height(), Some(height).filter(|height| *height != 0));
    }

    /// 動かした長方形は広い整数の和。収まらなければ、断る形は `None`、回る形は下の 32 ビット。
    #[test]
    fn moving_adds_to_every_side(rect in wide(), by in point()) {
        let wanted = carried(rect, by);
        let fits = wanted.iter().all(|side| i32::try_from(*side).is_ok());
        prop_assert_eq!(rect.moved(by).map(sides), fits.then_some(wanted));
        prop_assert_eq!(sides(rect.wrapped(by)), wanted.map(|side| i64::from(low(side))));
    }

    /// 角と大きさから作った長方形は、その角と大きさを持つ。32 ビットの符号付きに収まらなければ無し。
    #[test]
    fn a_corner_and_a_size_make_the_rectangle(x in edgy(), y in edgy(), width in edgy(), height in edgy()) {
        let [x, y, width, height] = [x, y, width, height].map(i32::cast_unsigned);
        let wanted = [x, y, width, height].map(i64::from);
        let [left, top, across, down] = wanted;
        let edges = [left, top, left.saturating_add(across), top.saturating_add(down)];
        let fits = wanted.iter().chain(&edges).all(|side| i32::try_from(*side).is_ok());
        prop_assert_eq!(Rect::<i32>::at(Point { x, y }, Size { width, height }).map(sides), fits.then_some(edges));
        let wide = Rect::<i64>::at(Point { x: left, y: top }, Size { width: across, height: down });
        prop_assert_eq!([wide.left, wide.top, wide.right, wide.bottom], edges);
    }

    /// 広い長方形を動かすと、画素も同じだけ動く。端では止まる。
    #[test]
    fn a_wide_rectangle_moves_and_stops_at_the_ends(rect in small(), x in any::<i64>(), y in any::<i64>()) {
        let stopped = |side: i64, by: i64| i64::try_from(i128::from(side).saturating_add(by.into()).clamp(i128::from(i64::MIN), i128::from(i64::MAX))).unwrap();
        let shifted = rect.shift(Point { x, y });
        prop_assert_eq!([shifted.left, shifted.top, shifted.right, shifted.bottom], [stopped(rect.left, x), stopped(rect.top, y), stopped(rect.right, x), stopped(rect.bottom, y)]);
    }

    /// 画面の座標とクライアントの座標は、左上の角だけずれていて、互いに戻る。
    #[test]
    fn screen_and_client_points_undo_each_other(rect in wide(), at in point()) {
        let screen = rect.to_screen(at);
        prop_assert_eq!((screen.x, screen.y), (low(i64::from(at.x).saturating_add(rect.left.into())), low(i64::from(at.y).saturating_add(rect.top.into()))));
        prop_assert_eq!(rect.to_client(screen), at);
        prop_assert_eq!(rect.to_screen(rect.to_client(at)), at);
    }

    /// 辺のどちら側かは、三角形の面積の二倍を座標の積の和 (靴ひもの式) で数えた値と同じ。
    #[test]
    fn the_edge_value_is_twice_the_signed_area(a in point(), b in point(), at in point()) {
        let corners = [a, b, at].map(|point| (i128::from(point.x), i128::from(point.y)));
        let [first, second, third] = corners;
        let shoelace = [(first, second), (second, third), (third, first)];
        let twice: i128 = shoelace.map(|((x, y), (next_x, next_y))| x.saturating_mul(next_y).saturating_sub(next_x.saturating_mul(y))).iter().sum();
        let [a, b, at] = [a, b, at].map(|point| Point { x: i64::from(point.x), y: i64::from(point.y) });
        // 32 ビットの座標の差の積は 64 ビットを超えうる。超えない間だけ、止めずに計算した値と同じ。
        let products = [(b.x.saturating_sub(a.x), at.y.saturating_sub(a.y)), (b.y.saturating_sub(a.y), at.x.saturating_sub(a.x))].map(|(one, other)| i128::from(one).saturating_mul(other.into()));
        if products.iter().chain([&twice]).all(|value| i64::try_from(*value).is_ok()) {
            prop_assert_eq!(i128::from(edge(a, b, at)), twice);
        }
    }
}

mod bands {
    use proptest::prelude::*;

    use crate::Rect;
    use crate::bands::{Keep, combine, joined};

    fn rects() -> impl Strategy<Value = Vec<Rect<i32>>> {
        let rect = (-6_i32..6, -6_i32..6, -1_i32..5, -1_i32..5).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) });
        prop::collection::vec(rect, 0..7)
    }

    fn holds(rects: &[Rect<i32>], x: i32, y: i32) -> bool {
        rects.iter().any(|rect| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom)
    }

    proptest! {
        /// `joined` は区間の点を変えず、左の昇順で、空も重なりも接するものも無い。
        #[test]
        fn joined_spans_keep_their_points(spans in prop::collection::vec((-8_i32..8, -8_i32..8), 0..8)) {
            let out = joined(spans.clone());
            for x in -9..9 {
                let within = |spans: &[(i32, i32)]| spans.iter().any(|&(left, right)| left <= x && x < right);
                prop_assert_eq!(within(&out), within(&spans));
            }
            prop_assert!(out.iter().all(|&(left, right)| left < right));
            prop_assert!(out.iter().zip(out.iter().skip(1)).all(|(before, after)| before.1 < after.0));
        }

        /// `combine` の点は集合の演算のとおりで、同じ点の集まりは同じ長方形の並びになる (帯の形は一つ)。
        #[test]
        fn combine_is_the_banded_set_operation(a in rects(), b in rects()) {
            for keep in [Keep::Either, Keep::Both, Keep::First, Keep::One] {
                let out = combine(&a, &b, keep);
                let mut cells = Vec::new();
                for y in -7..12 {
                    for x in -7..12 {
                        let (first, second) = (holds(&a, x, y), holds(&b, x, y));
                        let want = match keep {
                            Keep::Either => first || second,
                            Keep::Both => first && second,
                            Keep::First => first && !second,
                            Keep::One => first != second,
                        };
                        prop_assert_eq!(holds(&out, x, y), want);
                        if want {
                            cells.push(Rect { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) });
                        }
                    }
                }
                prop_assert_eq!(&out, &combine(&cells, &[], Keep::Either));
            }
        }
    }
}

proptest! {
    /// 原点を変えた長方形は大きさが同じで、左上が原点からの差。
    #[test]
    fn a_relative_rect_keeps_its_size(left in -100i32..100, top in -100i32..100, width in 0i32..100, height in 0i32..100, x in -100i32..100, y in -100i32..100) {
        let rect = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let found = rect.relative_to(Point { x, y });
        let expected = (left >= x && top >= y).then(|| (left.abs_diff(x), top.abs_diff(y)));
        prop_assert_eq!(found.map(|part| (part.left, part.top)), expected);
        prop_assert!(found.is_none_or(|part| (part.right.abs_diff(part.left), part.bottom.abs_diff(part.top)) == rect.size()));
    }
}

proptest! {
    /// 原点の分だけ戻した矩形は、同じ分動かせば元の矩形で、戻せないのはあふれる時だけ。
    #[test]
    fn moving_back_undoes_moving(left in any::<i32>(), top in any::<i32>(), x in prop_oneof![any::<i32>(), -8i32..8], y in prop_oneof![any::<i32>(), -8i32..8]) {
        let rect = Rect { left, top, right: left, bottom: top };
        let origin = Point { x, y };
        let back = rect.moved_back(origin);
        prop_assert_eq!(back.is_some(), left.checked_sub(x).is_some() && top.checked_sub(y).is_some());
        if let Some(back) = back {
            prop_assert_eq!(back.moved(origin), Some(rect));
        }
    }
}
