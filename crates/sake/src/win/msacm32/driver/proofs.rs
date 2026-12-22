//! msacm32 の番号の付け方と版の語の証明。Windows 実機との照合は guest/dxsound.c の縦断試験。

use super::{Object, STEP, VERSION};

/// どの種類のハンドルも、付けた順の番号に戻る。違う種類のハンドルは同じ値にならず、並びに無い値は番号を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_handle_ordinals() {
    let any = || match kani::any() {
        0u8 => Object::Driver,
        1 => Object::Open,
        2 => Object::Stream,
        _ => Object::Module,
    };
    let (kind, other, at, handle): (Object, Object, u32, u32) = (any(), any(), kani::any(), kani::any());
    if let Some(made) = kind.handle(at) {
        assert_eq!(kind.ordinal(made), Some(at));
        assert!(made != 0 && (other == kind || other.ordinal(made).is_none()));
    }
    let first = kind.first();
    assert_eq!(kind.ordinal(handle).is_some(), handle >= first && (handle - first) % STEP == 0);
}

/// 版の語は主の版が 5 の、上の 8 ビットに主の版、次の 8 ビットに副の版、下の 16 ビットに組み立ての番号を持つ語。
#[kani::proof]
#[kani::unwind(1)]
fn acm_version_word() {
    let [major, minor, high, low] = VERSION.to_be_bytes();
    assert_eq!((major, minor, u16::from_be_bytes([high, low])), (5, 0, 0));
}
