use super::Ground;
use super::{Button, Draw, Point, Size, Toolbar, placed, runs};

proptest::proptest! {
    /// 並びの矩形は、真の画素を一度ずつ覆う。
    #[test]
    fn runs_cover_exactly_the_set_pixels(width in 1usize..8, covered in proptest::collection::vec(proptest::bool::ANY, 0..48), x in -9i32..9, y in -9i32..9) {
        let mut seen = vec![0u8; covered.len()];
        for run in runs(i32::try_from(width).unwrap(), &covered) {
            let [left, top, right, bottom] = placed(run, Point { x, y });
            proptest::prop_assert_eq!(bottom.wrapping_sub(top), 1);
            for column in left.wrapping_sub(x)..right.wrapping_sub(x) {
                let at = usize::try_from(top.wrapping_sub(y)).unwrap().wrapping_mul(width).wrapping_add(usize::try_from(column).unwrap());
                seen[at] = seen[at].wrapping_add(1);
            }
        }
        proptest::prop_assert_eq!(seen, covered.iter().map(|&set| u8::from(set)).collect::<Vec<_>>());
    }
}

proptest::proptest! {
    /// 有効のボタンは画像を一つ、無効のボタンは形を版 5.82 で二つ、版 6 で一つ描き、区切りは画像を描かない。他の状態があれば絵が無い。
    #[test]
    fn paint_draws_one_face_per_button(buttons in proptest::collection::vec((0u8..6, proptest::bool::ANY), 0..6), version6 in proptest::bool::ANY, style in proptest::sample::select(vec![0x5000_0000u32, 0x5000_0B00])) {
        let buttons: Vec<Button> = buttons.iter().map(|&(state, separator)| Button { bitmap: 0, command: 0, state, style: u8::from(separator), data: 0, label: None }).collect();
        let odd = buttons.iter().any(|button| button.style == 0 && !matches!(button.state, 0 | 4));
        let per_disabled = if version6 { 1 } else { 2 };
        let faces: usize = buttons.iter().filter(|button| button.style == 0).map(|button| if button.state == 4 { 1 } else { per_disabled }).sum();
        let bar = Toolbar { buttons, images: 1, version6, ..Toolbar::default() };
        let drawn = bar.paint(style, Size { width: 160, height: 40 }, Ground::Face);
        proptest::prop_assert_eq!(drawn.is_none(), odd);
        if let Some(drawn) = drawn {
            let images = drawn.iter().filter(|draw| matches!(draw, Draw::Image { .. } | Draw::Shape { .. })).count();
            proptest::prop_assert_eq!(images, faces);
        }
    }
}
