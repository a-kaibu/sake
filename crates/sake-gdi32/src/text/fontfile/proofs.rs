//! ファイルのフォントの関数の測った旗 (`measured_flags`) の性質。Windows 実機との照合は guest/fontfile.c の縦断試験。

use super::measured_flags;

/// 受けるのは旗 0 か FR_PRIVATE (0x10) と NULL の予約の組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_file_flags() {
    let flags: u32 = kani::any();
    let reserved: u32 = kani::any();
    assert_eq!(measured_flags(flags, reserved), (flags == 0 || flags == 0x10) && reserved == 0);
}
