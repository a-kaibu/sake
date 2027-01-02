//! ぼかしを掛ける処理: 長方形の外は変わらず、中は横に広がる。

use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::plane::Plane;

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

#[test]
fn a_region_is_blurred_in_place() {
    let mut memory = Mapped::new(&[0; PLACES]);
    let plane = Plane { format: PixelFormat::Argb32, width: 5, height: 3, stride: 20, scan0: BASE };
    for at in 0..15 {
        memory.put_words(BASE + at * 4, &[if at == 7 { 0xFFFF_FFFF } else { 0xFF00_0000 }]).unwrap();
    }
    let params = Blur { radius: 1.0_f32.to_bits(), expand: 0 };
    let done = run(&mut memory.guest(), &plane, params, [1, 1, 3, 1]);
    assert_eq!(done, Ok(answer(Status::Ok)));
    assert_eq!(memory.read(BASE + 6 * 4), memory.read(BASE + 8 * 4));
    assert_ne!(memory.read(BASE + 6 * 4), Some(0xFF00_0000));
    assert_eq!(memory.read(BASE + 5 * 4), Some(0xFF00_0000));
    assert_eq!(memory.read(BASE + 12 * 4), Some(0xFF00_0000));
}
