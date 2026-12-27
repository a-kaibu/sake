//! DirectWrite の書体の番号と表とファイルの鍵の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use crate::face::{known_glyph, lent_table};
use crate::font::{Information, information, present};
use crate::object::{Lent};
use sake::guest::le_bytes;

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

/// 渡した表は名前だけで見つかり、見つかるのは名前の同じ表。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_lent_tables() {
    let tables: [Lent; 3] = core::array::from_fn(|_| Lent { tag: kani::any(), base: kani::any(), size: kani::any() });
    let tag: u32 = kani::any();
    match lent_table(&tables, tag) {
        Some(found) => assert!(found.tag == tag && tables.contains(&found)),
        None => assert!(tables.iter().all(|known| known.tag != tag)),
    }
}

/// 実体に在る番号はそのままで、無い番号は 0。文字は、グリフが 0 でないときだけ在る。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_known_glyphs() {
    let (glyph, glyphs): (u16, u32) = (kani::any(), kani::any());
    let known = known_glyph(glyph, glyphs);
    assert!(glyphs == 0 || u32::from(known) < glyphs);
    assert!(if u32::from(glyph) < glyphs { known == glyph } else { known == 0 });
    assert_eq!(present(glyph), u32::from(glyph != 0));
}

/// 寸法の 10 語は、順のまま、語ごとに下のバイトが先。
#[kani::proof]
#[kani::unwind(11)]
fn dwrite_design_words() {
    let metrics: [u16; 10] = kani::any();
    let bytes = le_bytes(&metrics);
    assert_eq!(bytes.len(), 20);
    let at: usize = kani::any();
    kani::assume(at < metrics.len());
    assert_eq!([bytes[2 * at], bytes[2 * at + 1]], metrics[at].to_le_bytes());
}
