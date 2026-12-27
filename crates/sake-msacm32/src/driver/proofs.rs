//! msacm32 の番号の付け方と版の語の証明。Windows 実機との照合は guest/dxsound.c の縦断試験。

use super::VERSION;

/// 版の語は主の版が 5 の、上の 8 ビットに主の版、次の 8 ビットに副の版、下の 16 ビットに組み立ての番号を持つ語。
#[kani::proof]
#[kani::unwind(1)]
fn acm_version_word() {
    let [major, minor, high, low] = VERSION.to_be_bytes();
    assert_eq!((major, minor, u16::from_be_bytes([high, low])), (5, 0, 0));
}
