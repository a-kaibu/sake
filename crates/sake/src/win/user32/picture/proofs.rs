//! アイコンの画素の規則の証明 (docs/proofs.tsv)。

use super::{BLACK, Part, WHITE, folder_pixel, mono_pixel, part_of};
use crate::win::gdi32::surface::Rgb;

/// 受ける旗は 1・2・3 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_part() {
    let flags: u32 = kani::any();
    let want = [None, Some(Part::Mask), Some(Part::Image), Some(Part::Normal)];
    assert_eq!(part_of(flags), if flags < 4 { want[flags as usize] } else { None });
}

/// DI_NORMAL は (元の色 AND 面 1) XOR 面 2、他の旗は面をそのまま写し、元の色によらない。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_pixel() {
    let (and, xor): (bool, bool) = kani::any();
    let old = Rgb { red: kani::any(), green: kani::any(), blue: kani::any() };
    let copied = |bit: bool| if bit { WHITE } else { BLACK };
    assert_eq!(mono_pixel(Part::Mask, and, xor, old), copied(and));
    assert_eq!(mono_pixel(Part::Image, and, xor, old), copied(xor));
    let mix = |old: u8| (if and { old } else { 0 }) ^ (if xor { 0xFF } else { 0 });
    assert_eq!(mono_pixel(Part::Normal, and, xor, old), Rgb { red: mix(old.red), green: mix(old.green), blue: mix(old.blue) });
}

/// フォルダーの絵は 32x32 の中にあり、周りに絵の無い画素を残す。
#[kani::proof]
#[kani::unwind(1)]
fn user_folder_pixel() {
    let (x, y): (u32, u32) = kani::any();
    let found = folder_pixel(x, y);
    if found.is_some() {
        assert!(x >= 2 && x <= 29 && y >= 5 && y <= 27);
    } else {
        assert!(x < 2 || x > 29 || y < 8 || y > 27);
    }
    kani::cover!(found.is_some() && y < 8);
}
