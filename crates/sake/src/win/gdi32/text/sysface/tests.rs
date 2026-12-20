//! 機械のフォント (msgothic.ttc) の面の読み出しを、別の読み手 (fontTools 4.69) で読んだ値と比べる。

use super::{Bitmap, FontFile, GlyphMetrics};

/// msgothic.ttc を読む (scripts/ci/fonts.sh が target/fonts に置く)。
fn gothic() -> FontFile {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.into_iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    FontFile::parse(bytes).unwrap()
}

/// UTF-16 の綴り。
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn the_collection_faces_are_named_in_every_language() {
    let file = gothic();
    let names: Vec<(Vec<Vec<u16>>, Vec<u16>)> = file.faces.iter().map(|face| (face.names.clone(), face.english.clone())).collect();
    assert_eq!(
        names,
        [
            (vec![units("MS Gothic"), units("ＭＳ ゴシック")], units("MS Gothic")),
            (vec![units("MS UI Gothic")], units("MS UI Gothic")),
            (vec![units("MS PGothic"), units("ＭＳ Ｐゴシック")], units("MS PGothic")),
        ]
    );
}

#[test]
fn the_gothic_strikes_cover_seven_to_twenty_two_pixels() {
    let file = gothic();
    for face in &file.faces {
        let ppems: Vec<u8> = face.strikes.iter().map(|strike| strike.ppem).collect();
        assert_eq!(ppems, (7..=22).collect::<Vec<u8>>());
        let lines: Vec<(i8, i8)> = face.strikes.iter().map(|strike| (strike.ascender, strike.descender)).collect();
        assert_eq!(&lines[3..9], [(8, -2), (9, -2), (10, -2), (11, -2), (12, -2), (12, -3)]);
    }
}

/// 面 `face` の文字 `ch` のグリフの番号。
fn glyph(file: &FontFile, face: usize, ch: char) -> u16 {
    let cp = u32::from(ch);
    file.faces[face].cmap.iter().find(|(code, _)| *code == cp).unwrap().1
}

#[test]
fn the_pgothic_twelve_pixel_letters_are_read_from_the_strike() {
    let file = gothic();
    let strike = file.faces[2].strikes.iter().position(|strike| strike.ppem == 12).unwrap();
    let a = file.bitmap(2, strike, glyph(&file, 2, 'A')).unwrap();
    assert_eq!(a, Bitmap { metrics: GlyphMetrics { height: 9, width: 6, bearing_x: 1, bearing_y: 9, advance: 8 }, rows: vec![0x30, 0x30, 0x48, 0x48, 0x48, 0xfc, 0x84, 0x84, 0x84] });
    let g = file.bitmap(2, strike, glyph(&file, 2, 'g')).unwrap();
    assert_eq!(g.metrics, GlyphMetrics { height: 7, width: 5, bearing_x: 0, bearing_y: 6, advance: 6 });
    // 52 の英字の送り幅の和 (大きさごと、ASCII の点の無い 7 から 9 を除く)。
    let sums: Vec<(u8, u32)> = file.faces[2]
        .strikes
        .iter()
        .enumerate()
        .filter(|(_, strike)| strike.ppem >= 10)
        .map(|(index, strike)| (strike.ppem, ('A'..='Z').chain('a'..='z').map(|ch| u32::from(file.bitmap(2, index, glyph(&file, 2, ch)).unwrap().metrics.advance)).sum()))
        .collect();
    assert_eq!(sums, [(10, 276), (11, 276), (12, 340), (13, 361), (14, 386), (15, 386), (16, 444), (17, 444), (18, 500), (19, 500), (20, 555), (21, 555), (22, 555)]);
    // 7 から 9 の大きさは ASCII の点を持たない。
    let small = file.faces[2].strikes.iter().position(|strike| strike.ppem == 7).unwrap();
    assert_eq!(file.bitmap(2, small, glyph(&file, 2, 'A')), None);
}
