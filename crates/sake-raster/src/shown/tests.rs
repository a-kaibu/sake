//! 面の画素の試験。

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::{Order, Shaded, Shown};
use crate::geom::Size;
use crate::shading::contents::Contents;

proptest! {
    #[test]
    fn a_resized_form_keeps_its_pixels(before in (0..6u32, 0..6u32), after in (0..6u32, 0..6u32), fill in any::<u8>()) {
        let pixel = |x: u32, y: u32| fill.wrapping_add(y.saturating_mul(6).saturating_add(x).to_le_bytes()[0]) | 1;
        let old: Vec<u8> = (0..before.1).flat_map(|y| (0..before.0).flat_map(move |x| [pixel(x, y); 4])).collect();
        let mut canvas = Shown::Pixels(old.clone());
        canvas.reflow(Size { width: before.0, height: before.1 }, Size { width: after.0, height: after.1 });
        let new = canvas.lend(std::mem::take);
        if old.is_empty() {
            prop_assert_eq!(new.len(), 0);
        } else {
            let expected: Vec<u8> = (0..after.1).flat_map(|y| (0..after.0).flat_map(move |x| [if x < before.0 && y < before.1 { pixel(x, y) } else { 0 }; 4])).collect();
            prop_assert_eq!(new, expected);
        }
    }
}

/// 見せた面は中身を写さずに渡り、後で元の資源を書き換えても変わらず、読むか書くときに青・緑・赤・0 の並びになる。
#[test]
fn a_shaded_face_is_painted_when_read() {
    let mut resource = Contents::of([1, 2, 3, 4].repeat(4));
    let [red, blue] = [Order::Rgba, Order::Bgra].map(|order| Shaded::new(resource.clone(), order));
    resource.change(|bytes| bytes.fill(9));
    assert!(red == red.clone() && red != blue);
    let [mut red, blue] = [red, blue].map(|shaded| Shown::Shaded(Box::new(shaded)));
    assert_eq!((red.bytes(), &*red.pixels(), blue.into_pixels()), (16, &[3, 2, 1, 0].repeat(4)[..], [1, 2, 3, 0].repeat(4)));
    assert!(red.is_drawn() && !Shown::default().is_drawn());
    red.lend(|pixels| pixels[0] = 7);
    assert_eq!(red, Shown::Pixels([vec![7, 2, 1, 0], [3, 2, 1, 0].repeat(3)].concat()));
}
