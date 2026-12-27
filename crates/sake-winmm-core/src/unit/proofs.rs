//! 時の単位の番号と位置の証明。

use super::{Pace, Unit};

/// 時の単位の番号は往復し、0・8・9 の他に無い。
#[kani::proof]
#[kani::unwind(1)]
fn mci_units() {
    let word: u32 = kani::any();
    match Unit::of(word) {
        Some(unit) => assert_eq!(unit.word(), word),
        None => assert!(!matches!(word, 0 | 8 | 9)),
    }
    let unit: Unit = kani::any();
    assert_eq!(Unit::of(unit.word()), Some(unit));
}

/// 単位の値から直した位置はフレームの初めで、フレームの単位では往復し、バイトの単位ではその手前の一番近いフレーム。
#[kani::proof]
#[kani::unwind(1)]
fn mci_positions() {
    let block: u32 = kani::any();
    kani::assume(matches!(block, 1 | 2 | 4));
    let (value, rate): (u32, u32) = (kani::any(), kani::any());
    let bytes = Unit::Bytes.place(value, Pace { rate, block });
    assert!(bytes <= value && value - bytes < block && bytes & (block - 1) == 0);
    assert_eq!(Unit::Bytes.measure(value, Pace { rate, block }), value);
    if let Some(at) = value.checked_mul(block) {
        assert_eq!(Unit::Samples.place(value, Pace { rate, block }), at);
        assert_eq!(Unit::Samples.measure(at, Pace { rate, block }), value);
    }
}

/// ミリ秒は最も近い整数 (半分は切り上げ)。8 ビットまでの一秒のバイト数と 16 ビットの位置。
#[kani::proof]
#[kani::unwind(1)]
fn mci_millis() {
    let (rate, bytes): (u8, u16) = (kani::any(), kani::any());
    kani::assume(rate != 0);
    let (rate, bytes) = (u32::from(rate), u32::from(bytes));
    let millis = u64::from(Unit::Millis.measure(bytes, Pace { rate, block: 1 }));
    let (twice, over) = (u64::from(bytes) * 2000, u64::from(rate));
    assert!(millis * 2 * over <= twice + over && twice < millis * 2 * over + over + 1);
}
