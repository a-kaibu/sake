//! 測った文字の範囲の証明 (docs/proofs.tsv)。

use super::is_measured_pair;

/// 測った組は、測った第一バイトと 0x40 から 0xFC の第二バイトの組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_extent_measured_pair() {
    let (first, trail): (u8, u8) = kani::any();
    let lead = (0x81..=0x9F).contains(&first) && !(0x85..=0x87).contains(&first) || (0xE0..=0xEA).contains(&first);
    assert_eq!(is_measured_pair(first, trail), lead && (0x40..=0xFC).contains(&trail));
    kani::cover!(is_measured_pair(first, trail));
    kani::cover!(!is_measured_pair(first, trail));
}

/// 覚えた幅で答えられない並びはいつも、答えられる並びは初めてのときだけ最後のエラーを 0 にする。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_extent_first() {
    let (mut texts, one, other): (_, bool, bool) = (crate::ansispan::Measured::default(), kani::any(), kani::any());
    assert!(texts.clears_error(one));
    assert_eq!(texts.clears_error(other), !other);
}
