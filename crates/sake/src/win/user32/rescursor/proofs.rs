//! UTF-16 の資源の名前の一語 (`ascii_unit`) とカーソルの像の並び (`Depth`) の性質。Windows 実機との照合は guest/findresw.c・
//! guest/cursor8.c・guest/rescursor.c の縦断試験。

use super::{COLOR_LEN, Depth, IMAGE_LIMIT, INFO_LEN, MEASURED_SIDE, ascii_unit};

/// 0x80 より小さい語だけをそのバイトにし、他の全ての語は断る。
#[kani::proof]
#[kani::unwind(1)]
fn resource_wide_ascii_units() {
    let unit: u16 = kani::any();
    match ascii_unit(unit) {
        Some(byte) => assert!(unit < 0x80 && u16::from(byte) == unit),
        None => assert!(unit >= 0x80),
    }
}

/// 受ける深さは 1 ビットと、256 色の 8 ビットだけで、像の面の行は 32 画素をちょうど収める。像の全体は読む上限を超えず、
/// 256 色の像がちょうど上限になる。
#[kani::proof]
#[kani::unwind(1)]
fn cursor_image_layout() {
    let (bits, used): (u16, u32) = (kani::any(), kani::any());
    let Some(depth) = Depth::of(bits, used) else {
        assert!(bits != 1 && (bits != 8 || used != 256));
        return;
    };
    let (colors, row) = depth.layout();
    assert_eq!(colors, 1usize << bits);
    let side = usize::try_from(MEASURED_SIDE).unwrap();
    assert_eq!(row * 8, side * usize::from(bits));
    let len = 4 + INFO_LEN + colors * COLOR_LEN + (row + side / 8) * side;
    let limit = usize::try_from(IMAGE_LIMIT).unwrap();
    assert!(len <= limit);
    assert_eq!(len == limit, bits == 8);
}
