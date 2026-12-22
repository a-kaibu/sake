//! msacm32 の番号の付け方と版の語の証明。Windows 実機との照合は guest/dxsound.c の縦断試験。

use super::{FIRST_ID, FIRST_OPEN, STEP, VERSION, numbered, ordinal};

/// 駆動部の番号と開いた駆動部のハンドルは、付けた順の番号に戻り、並びに無い値は番号を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_handle_ordinals() {
    let first = if kani::any() { FIRST_ID } else { FIRST_OPEN };
    let (at, handle): (u32, u32) = (kani::any(), kani::any());
    if let Some(made) = numbered(first, at) {
        assert_eq!(ordinal(first, made), usize::try_from(at).ok());
        assert!(made >= first);
    }
    assert_eq!(ordinal(first, handle).is_some(), handle >= first && (handle - first) % STEP == 0);
}

/// 版の語は主の版が 5 の、上の 8 ビットに主の版、次の 8 ビットに副の版、下の 16 ビットに組み立ての番号を持つ語。
#[kani::proof]
#[kani::unwind(1)]
fn acm_version_word() {
    let [major, minor, high, low] = VERSION.to_be_bytes();
    assert_eq!((major, minor, u16::from_be_bytes([high, low])), (5, 0, 0));
}
