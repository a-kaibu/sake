//! SetColorKey の旗の証明。

use super::key_flags;

/// SetColorKey の旗: 任意の旗で、受けるのは転送元のキー (8) と、範囲の印 (1) を足したものだけ。知らない旗は転送先のキーより先に断る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_color_key_flags() {
    let flags: u32 = kani::any();
    let expected = match flags {
        8 | 9 => None,
        0 | 1 | 0x20.. => Some(0x8007_0057),
        _ => Some(0x8876_00dc),
    };
    assert_eq!(key_flags(flags), expected);
}
