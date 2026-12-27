//! 書体の番号、実体の鍵、表の文字列の写しの証明。

use super::{BOLD, FamilyRow, FontRow, Look, OBLIQUE, Word, font_of, texts};
use crate::matching::Shape;

/// 任意の形。
fn any_shape() -> Shape {
    Shape { weight: kani::any(), stretch: kani::any(), style: kani::any() }
}

/// 名前と形の決まった行。`instance` が書体の番号、`simulations` が模倣。
const fn drawn_row(instance: u32, simulations: u32) -> FontRow {
    let shape = Shape { weight: 400, stretch: 5, style: 0 };
    FontRow { instance, shape, simulations, symbol: 0, metrics: [0; 10], names: &[], kind: 1, index: 0, faces: 1, glyphs: 1, path: "" }
}

/// 書体の答える番号は行の値で、太さ・幅・傾きと模倣だけが足した模倣で変わる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_look_answers() {
    let mut row = drawn_row(0, kani::any());
    row.shape = any_shape();
    (row.symbol, row.kind, row.index, row.glyphs) = (kani::any(), kani::any(), kani::any(), kani::any());
    let row: &'static FontRow = Box::leak(Box::new(row));
    let added: u32 = kani::any();
    let look = Look { row, added };
    let signed = |word| look.look_number(word).cast_signed();
    let shape = Shape { weight: signed(Word::Weight), stretch: signed(Word::Stretch), style: signed(Word::Style) };
    assert_eq!(shape, row.shape.simulated(added));
    assert_eq!(look.look_number(Word::Simulations), row.simulations | added);
    assert_eq!((look.look_number(Word::Symbol), look.look_number(Word::Kind), look.look_number(Word::Index), look.look_number(Word::Glyphs)), (row.symbol, row.kind, row.index, row.glyphs));
}

/// 模倣の行と模倣していない行を持つ家族から、どの書体の鍵でも、鍵の同じ書体を選ぶ。無い書体は選ばない。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_face_keys() {
    static ROWS: [FontRow; 4] = [drawn_row(0, 0), drawn_row(0, OBLIQUE), drawn_row(1, 0), drawn_row(2, 0)];
    static FAMILIES: [FamilyRow; 2] = [FamilyRow { names: &[], fonts: &[&ROWS[0], &ROWS[1]], real: &[&ROWS[0]] }, FamilyRow { names: &[], fonts: &[&ROWS[2]], real: &[&ROWS[2]] }];
    let at: usize = kani::any();
    kani::assume(at < ROWS.len());
    let added: u32 = kani::any();
    kani::assume(added <= BOLD | OBLIQUE && (ROWS[at].simulations == 0 || added == 0));
    let key = Look { row: &ROWS[at], added }.key();
    match font_of(&FAMILIES, key) {
        Some((family, look)) => assert!(look.key() == key && family.fonts.iter().any(|row| core::ptr::eq(*row, look.row))),
        None => assert_eq!(at, 3),
    }
}

/// 表の文字列の写しは、地域がそのままで、ASCII の文字列なら単位が文字の番号。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_table_texts() {
    let bytes: [u8; 2] = kani::any();
    kani::assume(bytes.is_ascii());
    let text = core::str::from_utf8(Box::leak(Box::new(bytes))).unwrap();
    let copied = texts(Box::leak(Box::new([("x", text)])));
    assert_eq!(copied.len(), 1);
    assert!(copied[0].0 == "x" && copied[0].1.len() == 2);
    assert!(copied[0].1[0] == u16::from(bytes[0]) && copied[0].1[1] == u16::from(bytes[1]));
}
