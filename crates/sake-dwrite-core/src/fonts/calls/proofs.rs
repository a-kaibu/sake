//! 情報の文字列の番号と、文字が在るかの性質。

use super::{Information, information, present};

/// 情報の文字列の番号は、1 から 19 が名前表の番号、20 と 21 が meta の印で、他には無い。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_information_ids() {
    /// 番号 1 から 19 の名前表の番号。
    const NAMES: [u16; 19] = [0, 5, 7, 8, 9, 12, 10, 11, 13, 14, 1, 2, 16, 17, 19, 4, 6, 20, 21];
    let id: u32 = kani::any();
    let expected = match id {
        1..=19 => Some(Information::Name(NAMES[usize::try_from(id - 1).unwrap()])),
        20 => Some(Information::Scripts(*b"dlng")),
        21 => Some(Information::Scripts(*b"slng")),
        _ => None,
    };
    assert_eq!(information(id), expected);
}

/// 文字は、グリフが 0 でないときだけ在る。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_present() {
    let glyph: u16 = kani::any();
    assert_eq!(present(glyph), u32::from(glyph != 0));
}
