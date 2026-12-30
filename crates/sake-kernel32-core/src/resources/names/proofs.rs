//! UTF-16 の資源の名前の一語 (`ascii_unit`) の性質。Windows 実機との照合は guest/findresw.c の縦断試験。

use super::ascii_unit;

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
