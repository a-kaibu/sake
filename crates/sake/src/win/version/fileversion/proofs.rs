//! 版の情報の入れ物の大きさ (`full_size`) と UTF-16 の道筋 (`ascii_unit`) の性質。Windows 実機との照合は guest/krkrpaths.c の縦断試験。

use super::{ascii_unit, full_size};

/// 資源の長さ (VS_VERSIONINFO の wLength は 16 ビット) の全てで、大きさは長さの 2 倍 + 4 ちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn version_full_size() {
    let len: u16 = kani::any();
    assert_eq!(full_size(u32::from(len)), u32::from(len) * 2 + 4);
    let any: u32 = kani::any();
    assert!(full_size(any) >= 4);
}

/// 道筋の一文字は 0x7F 以下だけがそのバイトになる。
#[kani::proof]
#[kani::unwind(1)]
fn version_wide_answers() {
    let unit: u16 = kani::any();
    match ascii_unit(unit) {
        Some(byte) => {
            assert!(unit < 0x80);
            assert_eq!(u16::from(byte), unit);
        }
        None => assert!(unit >= 0x80),
    }
}
