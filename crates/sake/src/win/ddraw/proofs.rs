//! DirectDraw の色のキーの検査と、モードの列挙の旗の性質。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Ok(None),
        (1, Some(value)) => Ok(Some(value)),
        _ => Err(0x8007_0057),
    };
    assert_eq!(super::surface::fast_key(flags, key), expected);
}

/// EnumDisplayModes の旗: 任意の旗で、測った 0 から 3 だけを受け、レートを渡すかは DDEDM_REFRESHRATES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_flags() {
    use super::query::Refresh;
    let flags: u32 = kani::any();
    match Refresh::of_flags(flags) {
        Some(Refresh::Each) => assert!(flags < 4 && flags & 1 == 1),
        Some(Refresh::Unasked) => assert!(flags < 4 && flags & 1 == 0),
        None => assert!(flags >= 4),
    }
}

/// モードの記述: 任意の縦横と周波数で、二つの形の大きさと、縦横・行のバイト数・周波数・深さの語が実機の位置にあり、形の違いは
/// 大きさの語だけ。
#[kani::proof]
#[kani::unwind(126)]
fn ddraw_mode_desc() {
    use super::query::{DescForm, mode_desc};
    let (width, height, rate): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (form, size) = if kani::any() { (DescForm::Second, 0x7c_u32) } else { (DescForm::First, 0x6c) };
    let Ok(bytes) = mode_desc((width, height, 32), rate, form) else { unreachable!() };
    let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    assert_eq!(bytes.len(), size as usize);
    assert_eq!((word(0), word(4)), (size, 0x4100e));
    assert_eq!((word(8), word(12), word(16), word(24)), (height, width, width.wrapping_mul(4), rate));
    assert_eq!((word(0x48), word(0x4c), word(0x54)), (0x20, 0x40, 32));
    assert_eq!((word(0x58), word(0x5c), word(0x60)), (0x00ff_0000, 0xff00, 0xff));
}
