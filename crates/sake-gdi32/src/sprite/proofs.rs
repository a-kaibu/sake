//! 絵を地に重ねる計算の Kani の検証。

use super::{component, over};

/// 任意の成分と不透明度: 足す分は、地 × (255 - 不透明度) を 255 で割った最も近い数。四つの成分は互いに混ざらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_sprite_over() {
    let (source, ground, alpha): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let share = (u32::from(ground) * (255 - u32::from(alpha)) + 127) / 255;
    assert_eq!(u32::from(component(source, ground, alpha)), (u32::from(source) + share).min(255));
    let (pixel, under): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
    let mixed = over(u32::from_le_bytes(pixel), u32::from_le_bytes(under)).to_le_bytes();
    let part: usize = kani::any();
    kani::assume(part < 4);
    assert_eq!(mixed[part], component(pixel[part], under[part], pixel[3]));
}
