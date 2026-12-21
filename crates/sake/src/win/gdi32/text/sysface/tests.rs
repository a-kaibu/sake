//! 機械のフォント (msgothic.ttc) の面の読み出しを、別の読み手 (fontTools 4.69) で読んだ値と比べる。

use super::{CharRange, FontFile, Panose};

/// msgothic.ttc を読む (scripts/ci/fonts.sh が target/fonts に置く)。
fn gothic() -> FontFile {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.into_iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    FontFile::parse(&bytes).unwrap()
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

/// 面 `face` の文字 `ch` のグリフの番号。
fn glyph(file: &FontFile, face: usize, ch: char) -> u16 {
    let cp = u32::from(ch);
    file.faces[face].cmap.iter().find(|(code, _)| *code == cp).unwrap().1
}

#[test]
fn the_pgothic_advances_follow_hmtx() {
    let file = gothic();
    let pgothic = &file.faces[2];
    assert_eq!(pgothic.advances.len(), 22289);
    assert_eq!(pgothic.advances[usize::from(glyph(&file, 2, 'A'))], 162);
    assert_eq!(pgothic.advances[usize::from(glyph(&file, 2, 'g'))], 118);
    let letters: u32 = ('A'..='Z').chain('a'..='z').map(|ch| u32::from(pgothic.advances[usize::from(glyph(&file, 2, ch))])).sum();
    assert_eq!(letters, 7091);
    // 寸法の欄 (三つの面で同じ、MS Gothic だけ等幅で平均の幅が広い)。
    let fields: Vec<_> = file.faces.iter().map(|face| (face.upm, face.win_ascent, face.average_width, face.box_width, face.weight, face.panose, face.fixed_pitch, face.char_range)).collect();
    assert_eq!(
        fields,
        [
            (256, 220, 128, 505, 400, Panose { family: 2, serif: 11 }, true, CharRange { first: 0, last: 65518 }),
            (256, 220, 107, 505, 400, Panose { family: 2, serif: 11 }, false, CharRange { first: 0, last: 65518 }),
            (256, 220, 107, 505, 400, Panose { family: 2, serif: 11 }, false, CharRange { first: 0, last: 65518 }),
        ]
    );
    let gothic_letters: u32 = ('A'..='Z').chain('a'..='z').map(|ch| u32::from(file.faces[0].advances[usize::from(glyph(&file, 0, ch))])).sum();
    assert_eq!(gothic_letters, 6656);
}

#[test]
fn the_faces_share_one_copy_of_the_strikes() {
    let file = gothic();
    assert_eq!(file.strikes.len(), 1);
    assert_eq!(file.faces.iter().map(|face| face.strikes).collect::<Vec<_>>(), [Some(0); 3]);
}
