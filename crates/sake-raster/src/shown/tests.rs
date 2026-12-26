//! 面の画素の試験。

use proptest::prelude::{any, prop, prop_assert_eq, proptest};

use super::{Order, Shaded, Shown};
use crate::geom::Size;
use crate::shading::contents::Contents;

proptest! {
    /// 大きさを変えた面は、前の画素の始めを残し、増えた所は 0。塗った面も、画素の無い面だけが描かれていない。
    #[test]
    fn a_sized_face_keeps_its_start(pixels in prop::collection::vec(any::<u8>(), 0..64), bytes in 0..96usize, shaded: bool) {
        let pixels = if shaded { pixels[..pixels.len() & !3].to_vec() } else { pixels };
        let shown = if shaded { Shown::Shaded(Box::new(Shaded::new(Contents::of(pixels.clone()), Order::Bgra))) } else { Shown::Pixels(pixels) };
        prop_assert_eq!(shown.is_drawn(), shaded || shown.bytes() != 0);
        let before = shown.clone().into_pixels();
        let same = before.len() == bytes;
        let after = shown.clone().sized(bytes);
        prop_assert_eq!(after == shown, same || (!shaded && before.len() == bytes));
        let after = after.into_pixels();
        prop_assert_eq!(after.len(), bytes);
        for (at, value) in after.iter().enumerate() {
            prop_assert_eq!(*value, before.get(at).copied().unwrap_or(0));
        }
    }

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
