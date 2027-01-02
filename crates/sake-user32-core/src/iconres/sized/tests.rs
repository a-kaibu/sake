use proptest::prelude::*;
use sake_geom::Size;

use super::{Group, Wanted, choose, sized};

/// 幅 `sides` の像を持つ組の内容。番号は 1 から。
fn group(sides: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0, u8::try_from(sides.len()).unwrap(), 0];
    for (id, &side) in (1u16..).zip(sides) {
        out.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&id.to_le_bytes());
    }
    out
}

/// 一辺 `side` の不透明な灰色の 32 ビットのアイコンの DIB。
fn dib(side: u32) -> Vec<u8> {
    let mut out: Vec<u8> = [40, side, side.wrapping_mul(2)].iter().flat_map(|word| word.to_le_bytes()).collect();
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.resize(40, 0);
    out.extend((0..side.wrapping_mul(side)).flat_map(|_| 0xff80_8080u32.to_le_bytes()));
    let mask = usize::try_from(side.div_ceil(32).wrapping_mul(4).wrapping_mul(side)).unwrap();
    out.resize(out.len().wrapping_add(mask), 0);
    out
}

const fn square(side: u32) -> Size<u32> {
    Size { width: side, height: side }
}

#[test]
fn the_smallest_image_not_smaller_is_taken() {
    let table = group(&[48, 8, 32, 16]);
    for (asked, taken) in [(11, 16), (16, 16), (20, 32), (40, 48), (64, 48), (4, 8)] {
        assert_eq!(choose(&table, square(asked)).unwrap().side, taken, "{asked}");
    }
    assert!(choose(&table, square(0)).is_err());
    assert_eq!(choose(&group(&[16]), square(0)).unwrap().side, 16);
}

#[test]
fn an_exact_size_is_taken_as_it_is() {
    let made = sized(&dib(16), Group { id: 1, side: 16 }, Wanted { size: square(16), wide: false }).unwrap();
    assert_eq!((made.size, made.hot), (Size { width: 16, height: 16 }, sake_geom::Point { x: 8, y: 8 }));
    assert!(sized(&dib(16), Group { id: 1, side: 16 }, Wanted { size: square(11), wide: false }).is_err());
    assert!(sized(&dib(16), Group { id: 1, side: 16 }, Wanted { size: square(24), wide: true }).is_err());
    assert_eq!(sized(&dib(16), Group { id: 1, side: 16 }, Wanted { size: square(11), wide: true }).unwrap().size, Size { width: 11, height: 11 });
}

/// 一辺 16 の、8 ビットの灰色の DIB は像の大きさのままだけ作る。
#[test]
fn an_eight_bit_image_is_not_resized() {
    let mut image: Vec<u8> = [40u32, 16, 32].iter().flat_map(|word| word.to_le_bytes()).collect();
    image.extend_from_slice(&[1, 0, 8, 0]);
    image.resize(40 + 256 * 4 + 16 * 16 + 16 * 4, 0);
    let at = |side| sized(&image, Group { id: 1, side: 16 }, Wanted { size: square(side), wide: true });
    assert_eq!(at(16).unwrap().size, Size { width: 16, height: 16 });
    assert!(at(11).is_err());
}

proptest! {
    #[test]
    fn any_bytes_are_answered_or_refused(group in prop::collection::vec(any::<u8>(), 0..64), image in prop::collection::vec(any::<u8>(), 0..96), side in 0u32..40, wide in any::<bool>()) {
        if let Ok(chosen) = choose(&group, square(side)) {
            let answered = sized(&image, chosen, Wanted { size: square(side), wide }).map(|made| made.size.width);
            prop_assert!(answered.is_err() || side == 0 || answered == Ok(side));
        }
    }
}

#[test]
fn a_transparent_colour_does_not_bleed() {
    let mut image = dib(16);
    for (at, pixel) in image.get_mut(40..1064).unwrap().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *pixel = if at.is_multiple_of(2) { 0x00ff_0000u32 } else { 0xff00_00ffu32 }.to_le_bytes();
    }
    let made = sized(&image, Group { id: 1, side: 16 }, Wanted { size: square(8), wide: true }).unwrap();
    let super::super::Plane::Alpha(pixels) = made.xor else { panic!("透明度つきの面でない") };
    assert!(pixels.iter().all(|pixel| pixel & 0x00ff_0000 == 0 && pixel & 0xff == 0xff));
}
