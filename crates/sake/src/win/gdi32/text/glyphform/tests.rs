//! 字の形を、CI の Windows の GetGlyphOutlineW の画素と比べる (msgothic.ttc の MS PGothic の高さ -24)。

use super::{Form, Shade, form, lit, packed};
use crate::win::gdi32::text::bytecode::Ppem;
use crate::win::gdi32::text::sysface::FontFile;
use proptest::prelude::*;

/// 空白 のグリフの番号 (cmap)。
const GLYPH_SPACE: u16 = 16076;
/// `!` のグリフの番号 (cmap)。
const GLYPH_MARK: u16 = 16077;
/// 襖 のグリフの番号 (cmap)。
const GLYPH_SCREEN: u16 = 12348;

/// グリフ `glyph` の 24 画素の形 (行の箱は GetTextMetrics の上がり 21・下がり 3)。
fn letter(glyph: u16, shade: Shade, bold: bool) -> Option<Form> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    let file = FontFile::parse("msgothic.ttc", bytes).unwrap();
    form(&file.hinted(&file.faces[2], glyph, Ppem { wide: 24, tall: 24 }).unwrap(), shade, bold, (-3, 21))
}

/// 行ごとの濃さの字: 濃さに `0` の番号を足した字。
fn picture(form: &Form) -> Vec<String> {
    form.rows.iter().map(|row| row.iter().map(|shade| char::from(shade.wrapping_add(b'0'))).collect()).collect()
}

/// GRAY8 の `!` と、縦に隣り合う細い隙間の上だけを埋める GGO_BITMAP の U+8956 (襖) が Windows の画素と同じこと。
#[test]
fn the_letters_are_the_measured_ones() {
    let mark = letter(GLYPH_MARK, Shade::Of64, false).unwrap();
    assert_eq!((mark.left, mark.top, mark.width, mark.height), (1, 17, 3, 17));
    assert_eq!(picture(&mark), ["@HF", "Xph", "Xph", "Pp`", "Pp`", "Kp[", "HpX", "FpV", "@pP", "@pP", "9pI", "2@6", "000", "000", "9H?", "HpX", "?XI"]);
    // 太さ 700 は濃さを右へ 1 画素ずらして足し、64 (p) で止める。
    let bold = letter(GLYPH_MARK, Shade::Of64, true).unwrap();
    assert_eq!((bold.width, picture(&bold)[0].as_str()), (4, "@X^F"));
    let screen = letter(GLYPH_SCREEN, Shade::Bit, false).unwrap();
    assert_eq!((screen.left, screen.top, screen.width, screen.height), (1, 20, 22, 22));
    let bits: Vec<String> = picture(&screen).iter().map(|row| row.replace('0', ".")).collect();
    assert_eq!(
        bits,
        [
            "...11........1........",
            "...11........11.......",
            "...11.......11........",
            "...11...111111111111..",
            "...11.1.111111111111..",
            "11111111111111111.11..",
            "1111111.1111111..111..",
            ".....11.11.1.11.1.11..",
            "....11..11.111111.11..",
            "...11.1.111111111111..",
            "..111.1111..111...11..",
            "..11111.11.111111.11..",
            ".11111..1111.11.1111..",
            "11.1111.111..11...11..",
            "1..11.11.....11.......",
            "...11..11111111111111.",
            "...11..11111111111111.",
            "...11........111......",
            "...11.......11.11.....",
            "...11......11...111...",
            "...11.111111.....11111",
            "...11.1111.........11.",
        ]
    );
    assert_eq!(packed(&screen.rows[0], Shade::Bit, 4), [0x18, 0x04, 0, 0]);
    // 輪郭の無い空白は点が無い。
    assert_eq!(letter(GLYPH_SPACE, Shade::Of64, false), None);
}

proptest! {
    /// 重なってもよい範囲の列が、どれかの範囲に入る列を一度ずつ小さい順に並べたものであること。
    #[test]
    fn overlapping_spans_light_a_column_once(spans in proptest::collection::vec((-20i64..20, 1i64..12).prop_map(|(start, length)| (start, start.wrapping_add(length))), 0..6)) {
        let want: Vec<i64> = (-20..32).filter(|column| spans.iter().any(|(start, end)| (*start..*end).contains(column))).collect();
        prop_assert_eq!(lit(spans), want);
    }
}
