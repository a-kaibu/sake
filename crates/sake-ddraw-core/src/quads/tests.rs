//! 矩形の写しの計算の性質。実機の答えとの一致は guest/d3d7halcopy が見る。

use proptest::prelude::*;

use super::*;

/// 描画先の (3, 5) へ、40x24 のテクスチャの (8, 4) から 20x10 を写す四角。
fn corners() -> [[u32; WORDS]; 4] {
    let corner = |x: f32, y: f32| [2.5 + x, 4.5 + y, 1.0, 1.0, (8.0 + x) / 40.0, (4.0 + y) / 24.0].map(f32::to_bits);
    [corner(0.0, 0.0), corner(20.0, 0.0), corner(0.0, 10.0), corner(20.0, 10.0)]
}

#[test]
fn only_aligned_quads_are_copies() {
    let good = corners();
    let size = Texture { width: 40, height: 24 };
    let want = (Rect { left: 8, top: 4, right: 28, bottom: 14 }, Rect { left: 3, top: 5, right: 23, bottom: 15 });
    assert_eq!(quad(&good, size), Some(want));
    assert_eq!(quad(&good, Texture { width: 41, ..size }), None);
    for at in 0..4 {
        for word in 0..WORDS {
            let mut bent = good;
            bent[at][word] ^= 1;
            assert_eq!(quad(&bent, size), None, "頂点 {at} の語 {word}");
        }
    }
    let [a, b, c, d] = good;
    assert_eq!(quad(&[b, a, d, c], size), None);
    assert_eq!(quad(&[a, a, a, a], size), None);
}

fn rect() -> impl Strategy<Value = Rect> {
    (-500..500i32, -500..500i32, 0..500i32, 0..500i32).prop_map(|(left, top, wide, high)| Rect { left, top, right: left.saturating_add(wide), bottom: top.saturating_add(high) })
}

proptest! {
    /// 境に揃った四角は写しで、どの頂点のどの語が変わっても写しでない。
    #[test]
    fn a_quad_on_the_edges_is_its_two_rects(
        (width, left, wide) in (1..=1024u16).prop_flat_map(|width| (0..width).prop_flat_map(move |left| (Just(width), Just(left), 1..=width.saturating_sub(left)))),
        (height, top, high) in (1..=1024u16).prop_flat_map(|height| (0..height).prop_flat_map(move |top| (Just(height), Just(top), 1..=height.saturating_sub(top)))),
        (x, y) in (-2000..2000i16, -2000..2000i16), (at, word, change) in (0..4usize, 0..WORDS, 1..=u32::MAX),
    ) {
        let corner = |right: u16, down: u16| {
            let texel = |start: u16, step: u16, whole: u16| f32::from(start.saturating_add(step)) / f32::from(whole);
            [f32::from(x) + f32::from(right) - 0.5, f32::from(y) + f32::from(down) - 0.5, 1.0, 1.0, texel(left, right, width), texel(top, down, height)].map(f32::to_bits)
        };
        let mut corners = [corner(0, 0), corner(wide, 0), corner(0, high), corner(wide, high)];
        let placed = |x: i32, y: i32| Rect { left: x, top: y, right: x.saturating_add(i32::from(wide)), bottom: y.saturating_add(i32::from(high)) };
        let size = Texture { width, height };
        prop_assert_eq!(quad(&corners, size), Some((placed(i32::from(left), i32::from(top)), placed(i32::from(x), i32::from(y)))));
        if let Some(own) = corners.get_mut(at).and_then(|corner| corner.get_mut(word)) {
            *own ^= change;
        }
        prop_assert_eq!(quad(&corners, size), None);
    }

    #[test]
    fn a_placed_rect_keeps_its_size(x in any::<i32>(), y in any::<i32>(), size in rect()) {
        if let Some(placed) = placed_at(Point { x, y }, &size) {
            prop_assert_eq!((placed.left, placed.top, placed.width(), placed.height()), (x, y, size.width(), size.height()));
        }
    }

    #[test]
    fn a_cut_moves_with_the_quad(from in rect(), to in rect(), seen in rect()) {
        let source = Cut { from, to, seen }.source();
        prop_assert!(source.is_some());
        if let Some(source) = source {
            prop_assert_eq!((source.width(), source.height()), (seen.width(), seen.height()));
            prop_assert_eq!(source.left.saturating_sub(seen.left), from.left.saturating_sub(to.left));
            prop_assert_eq!(source.top.saturating_sub(seen.top), from.top.saturating_sub(to.top));
        }
    }
}
