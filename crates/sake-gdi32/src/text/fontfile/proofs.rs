//! ファイルのフォントの関数の旗の範囲 (`measured_scope`) の性質。Windows 実機との照合は guest/fontfile.c・fontpubmix.c の縦断試験。

use super::measured_scope;
use sake_gdi32_core::memfonts::Scope;

/// 受けるのは旗 0 (システム全体) か FR_PRIVATE (0x10、プロセスだけ) と NULL の予約の組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_file_flags() {
    let flags: u32 = kani::any();
    let reserved: u32 = kani::any();
    let expected = match (flags, reserved) {
        (0, 0) => Some(Scope::Public),
        (0x10, 0) => Some(Scope::Private),
        _ => None,
    };
    assert_eq!(measured_scope(flags, reserved), expected);
}
