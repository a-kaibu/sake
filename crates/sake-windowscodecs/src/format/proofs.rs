//! 形式と GUID の対応の性質。Windows 実機との照合は guest/wicbitmap.c。

use super::{DONT_CARE, format_of, guid_of};
use sake_image::Format;

/// 全ての形式で: GUID は同じ形式に戻る。GUID_WICPixelFormatDontCare は形式でない。
#[kani::proof]
#[kani::unwind(33)]
fn wic_formats_round_trip() {
    let at: usize = kani::any();
    kani::assume(at < Format::ALL.len());
    let format = Format::ALL[at];
    assert_eq!(format_of(guid_of(format)), Some(format));
    assert!(format_of(DONT_CARE).is_none());
}
