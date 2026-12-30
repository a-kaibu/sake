//! GDI 実装の Kani ハーネス。API 全体でなく、対象の関数だけを確かめる。

use sake_raster::geom::Point;
use crate::surface::Operands;

/// kikizake GDI.ROP3.TRUTH。任意のビット位置に他のビットが影響しないことも調べる。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_rop3_bit() {
    let code: u8 = kani::any();
    let (p, s, d): (u32, u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(p) << 2) | (bit(s) << 1) | bit(d);
    assert_eq!(bit(super::surface::rop3(code, Operands { pattern: p, source: s, destination: d })), u32::from(code >> index) & 1);
}

/// GetTextFaceA のメモリのフォントの名前: NUL の前の ASCII の字はそのまま 1 バイトになり、ASCII でない字があれば拒む。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_face_ascii() {
    let units: [u16; 3] = kani::any();
    let got = super::text::ascii_face(&units);
    let end = if units[0] == 0 { 0 } else if units[1] == 0 { 1 } else if units[2] == 0 { 2 } else { 3 };
    let ascii = (0..end).all(|at| units[at] < 0x80);
    match got {
        Some(bytes) => {
            assert!(ascii);
            assert_eq!(bytes.len(), end);
            for at in 0..end {
                assert_eq!(u16::from(bytes[at]), units[at]);
            }
        }
        None => assert!(!ascii),
    }
}

/// CreateDIBSection の使い方: 0 は RGB、1 はパレットの番号、他は範囲の外。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_usage() {
    use super::api::{DibUsage, dib_usage};
    let usage: u32 = kani::any();
    let expected = match usage {
        0 => DibUsage::Rgb,
        1 => DibUsage::Palette,
        _ => DibUsage::Invalid,
    };
    assert_eq!(dib_usage(usage), expected);
}

/// 中間調のパレットの表: 256 項目で、0 から 9 と 246 から 255 は旗 0、他は旗 PC_NOCOLLAPSE (4)。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_halftone_flags() {
    let index: usize = kani::any();
    kani::assume(index < 256);
    let entries = &super::palette::HALFTONE_ENTRIES;
    assert_eq!(entries.len(), 256);
    let flags = entries[index] >> 24;
    assert_eq!(flags, if index < 10 || index >= 246 { 0 } else { 4 });
}

/// 書体の列挙の名前の照合: 両方 NULL、または ASCII の大文字と小文字を除いて同じ 2 バイトまでの名前だけが合う。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_font_name_matches() {
    use crate::text::fontlist::name_matches;
    let known: [u8; 2] = kani::any();
    let asked: [u8; 2] = kani::any();
    let known_len: usize = kani::any();
    let asked_len: usize = kani::any();
    kani::assume(known_len <= 2 && asked_len <= 2);
    let known = &known[..known_len];
    let asked = &asked[..asked_len];
    let fold = |byte: u8| if byte.is_ascii_uppercase() { byte + 32 } else { byte };
    let same = known_len == asked_len && known.iter().zip(asked).all(|(a, b)| fold(*a) == fold(*b));
    assert_eq!(name_matches(Some(known), Some(asked)), same);
    assert!(name_matches(None, None));
    assert!(!name_matches(None, Some(asked)));
    assert!(!name_matches(Some(known), None));
}

/// 矩形から矩形を除いた残りの四つは、前の点のうち除いた矩形に無い点をちょうど一度ずつ含む。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_region_remove() {
    let area = |[left, top, right, bottom]: [i32; 4]| super::surface::Area { left: left.into(), top: top.into(), right: right.into(), bottom: bottom.into() };
    let (whole, cut) = (area(kani::any()), area(kani::any()));
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let (x, y) = (i64::from(x), i64::from(y));
    let [above, below, left, right] = whole.pieces(cut).map(|piece| u32::from(piece.contains(Point { x, y })));
    assert_eq!(above + below + left + right, u32::from(whole.contains(Point { x, y }) && !cut.contains(Point { x, y })));
}

/// 画面は装置のパレットを持たない: 全ての画面で RASTERCAPS に RC_PALETTE が無く、パレットの使い方の答えは SYSPAL_ERROR。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_no_system_palette() {
    use sake::run::Screen;
    let screen = if kani::any() { Screen::Xga } else { Screen::Hd };
    let raster = crate::device::told_cap(screen, 38);
    assert!(raster & 0x100 == 0 && sake_gdi32_core::palette::system::NO_PALETTE == 0);
}
