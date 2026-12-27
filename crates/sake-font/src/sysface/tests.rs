//! 機械のフォント (msgothic.ttc) の面の読み出しを、別の読み手 (fontTools 4.69) で読んだ値と比べる。

use crate::bytecode::Raster;
use super::{family_names, spellings, CharRange, FontFile, MachineFonts, OutlineUnits, Panose, ScanControl};
use crate::bytecode::{Ppem, Set};
use crate::cleartype::Dropout;
use sake_save::{LoadError, read, read_with, write};
use crate::ttf::Reader;
use proptest::prelude::*;

/// msgothic.ttc を読む (`sake-ci fonts` が target/fonts に置く)。
#[must_use]
pub(crate) fn gothic() -> FontFile {
    FontFile::parse(&sake_testkit::machine_font("msgothic.ttc").unwrap()).unwrap()
}

/// UTF-16 の綴り。
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn the_collection_faces_are_named_in_every_language() {
    let file = gothic();
    let names: Vec<(Vec<Vec<u16>>, Vec<u16>, Vec<u16>)> = file.faces.iter().map(|face| (face.names.clone(), face.english.clone(), face.japanese.clone())).collect();
    assert_eq!(
        names,
        [
            (vec![units("MS Gothic"), units("ＭＳ ゴシック")], units("MS Gothic"), units("ＭＳ ゴシック")),
            (vec![units("MS UI Gothic")], units("MS UI Gothic"), units("MS UI Gothic")),
            (vec![units("MS PGothic"), units("ＭＳ Ｐゴシック")], units("MS PGothic"), units("ＭＳ Ｐゴシック")),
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
            (256, 220, 128, 505, 400, Panose { family: 2, serif: 11, proportion: 9 }, true, CharRange { first: 0, last: 65518 }),
            (256, 220, 107, 505, 400, Panose { family: 2, serif: 11, proportion: 0 }, false, CharRange { first: 0, last: 65518 }),
            (256, 220, 107, 505, 400, Panose { family: 2, serif: 11, proportion: 0 }, false, CharRange { first: 0, last: 65518 }),
        ]
    );
    let gothic_letters: u32 = ('A'..='Z').chain('a'..='z').map(|ch| u32::from(file.faces[0].advances[usize::from(glyph(&file, 0, ch))])).sum();
    assert_eq!(gothic_letters, 6656);
}

/// GetOutlineTextMetricsA の寸法の欄 (三つの面で同じ、PANOSE の等幅の印だけ違う) と、日本語の名前。
#[test]
fn the_pgothic_outline_units_are_read() {
    let file = gothic();
    let units_of = |panose: [u8; 10]| OutlineUnits {
        panose,
        embedding: 8,
        selection: 0x40,
        slope: [1, 0],
        italic_angle: 0,
        typo: [220, -36, 0],
        bounds: [-250, -35, 255, 220],
        mac: [220, -36, 0],
        lowest_ppem: 25,
        subscript: [128, 128, 0, 92],
        superscript: [128, 128, 0, 220],
        strikeout: [13, 66],
        underline: [-17, 19],
    };
    assert_eq!(file.faces[0].outline, units_of([2, 11, 6, 9, 7, 2, 5, 8, 2, 4]));
    assert_eq!(file.faces[1].outline, units_of([2, 11, 6, 0, 7, 2, 5, 8, 2, 4]));
    assert_eq!(file.faces[2].outline, units_of([2, 11, 6, 0, 7, 2, 5, 8, 2, 4]));
    let japanese: Vec<(u16, Vec<u16>)> = file.faces[2].spellings.iter().filter(|spelling| spelling.language == 0x411).map(|spelling| (spelling.id, spelling.units.clone())).collect();
    assert_eq!(japanese, [(1, units("ＭＳ Ｐゴシック")), (2, units("標準")), (3, units("Microsoft:ＭＳ Ｐゴシック")), (4, units("ＭＳ Ｐゴシック"))]);
}

#[test]
fn the_faces_share_one_copy_of_the_strikes() {
    let file = gothic();
    assert_eq!(file.strikes.len(), 1);
    assert_eq!(file.faces.iter().map(|face| face.bitmaps).collect::<Vec<_>>(), [Some(0); 3]);
}

#[test]
fn the_outlines_keep_their_control_points() {
    let file = gothic();
    let read = |ch: char| -> Vec<Vec<(i16, i16, bool)>> {
        let contours = file.contours(&file.faces[0], glyph(&file, 0, ch)).unwrap();
        contours.iter().map(|contour| contour.iter().map(|point| (point.x, point.y, point.on)).collect()).collect()
    };
    assert_eq!(read('|'), [[(74, 220, true), (74, -35, true), (54, -35, true), (54, 220, true)]]);
    let paren = [(68, 26, false), (18, -23, true), (7, -12, true), (53, 31, false), (53, 92, true), (53, 153, false), (7, 196, true), (18, 207, true), (68, 158, false), (68, 92, true)];
    assert_eq!(read(')'), [paren]);
    assert_eq!(read(' '), Vec::<Vec<(i16, i16, bool)>>::new());
}

#[test]
fn the_small_sizes_use_bitmaps_and_instructions() {
    for face in &gothic().faces {
        assert_eq!(face.behaviors, [(9, 9), (20, 5), (65535, 11)]);
        assert_eq!(face.strikes, (7..=22).collect::<Vec<u8>>());
        assert!((1..23).all(|ppem| !face.draws_plain_outlines(ppem)));
        assert!((23..300).all(|ppem| face.draws_plain_outlines(ppem)));
        assert!((1..21).all(|ppem| face.grays(ppem) == Some(false)));
        assert!((21..300).all(|ppem| face.grays(ppem) == Some(true)));
    }
}

#[test]
fn the_scan_control_comes_from_the_prep_program() {
    for face in &gothic().faces {
        assert_eq!(face.scan_control, Some(ScanControl { filled: 64, stubs: 17 }));
        assert_eq!([17, 18, 64, 65].map(|ppem| face.dropout(ppem)), [None, Some(Dropout::WithoutStubs), Some(Dropout::WithoutStubs), Some(Dropout::Off)]);
    }
    // 命令を実行した大きさごとの補い方とも同じ。
    let file = gothic();
    for (face, ppem) in file.faces.iter().flat_map(|face| (18..=255).map(move |ppem| (face, ppem))) {
        assert_eq!(file.hinted(face, 1, Ppem { wide: ppem, tall: ppem }).map(|glyph| glyph.dropout), face.dropout(ppem), "{ppem}");
    }
    let program = ScanControl { filled: 0x1234, stubs: 0x56 }.program();
    assert_eq!(ScanControl::read(&program), Some(ScanControl { filled: 0x1234, stubs: 0x56 }));
    // 一つでも違う命令や短い prep は断る。
    for at in (0..program.len()).filter(|at| !matches!(at, 3 | 4 | 9 | 10)) {
        let mut other = program;
        other[at] ^= 0x04;
        assert_eq!(ScanControl::read(&other), None, "{at}");
    }
    assert_eq!(ScanControl::read(&program[..33]), None);
}

/// 三つの面は、字の並びで形も幅も替えないこと。替える特徴を持つメイリオは替えること。
#[test]
fn the_gothic_faces_do_not_reshape() {
    let file = gothic();
    assert_eq!(file.faces.iter().map(|face| file.reshapes(face)).collect::<Vec<_>>(), [false; 3]);
    let other = FontFile::parse(&sake_testkit::machine_font("meiryo.ttc").unwrap()).unwrap();
    assert!(other.faces.iter().all(|face| other.reshapes(face)));
}

/// LTSH の yPels を fontTools 4.69 で読んだ値と比べること: 等幅の面は表が無く、MS UI Gothic のかなは全て 1、MS PGothic のかなは字ごと。
#[test]
fn the_linear_sizes_are_read() {
    let file = gothic();
    let of = |face: usize, ch| file.linear_from(&file.faces[face], glyph(&file, face, ch));
    let letters = ['A', 'ｱ', 'ｩ', 'ﾀ', 'ぐ', 'ち', 'ァ', 'ー', '漢'];
    assert_eq!(letters.map(|ch| of(0, ch)), [None; 9]);
    assert_eq!(letters.map(|ch| of(1, ch)), [Some(1); 9]);
    assert_eq!(letters.map(|ch| of(2, ch)), [1, 18, 27, 19, 31, 12, 32, 14, 1].map(Some));
    assert_eq!(file.linear_from(&file.faces[2], u16::MAX), None);
}

/// 送り幅の両端が、箱の左の端から fontTools 4.69 で読んだ左の余白だけ左と、そこから送り幅だけ右であること。hmtx の外のグリフは断ること。
#[test]
fn the_advance_starts_at_the_left_bearing() {
    let file = gothic();
    let of = |face: usize, ch, left| file.sides(&file.faces[face], glyph(&file, face, ch), left);
    assert_eq!([of(0, 'A', 4), of(0, '漢', 14), of(2, 'ｱ', 11), of(2, 'ｱ', 8), of(2, ' ', 0)], [[0, 128], [0, 256], [0, 158], [-3, 155], [0, 78]].map(Some));
    // numberOfHMetrics (22289) から後ろのグリフは、最後の送り幅と、左の余白だけの並び。
    let last = file.faces[0].advances[22288];
    assert_eq!([22289, 22290].map(|glyph| file.sides(&file.faces[0], glyph, 0).map(|[start, end]| end - start)), [Some(i64::from(last)); 2]);
    assert_eq!(file.sides(&file.faces[2], u16::MAX, 0), None);
}

/// usLastCharIndex の 0xFFFF は、対応にある 0xFFFF より小さい最後の文字に替わり、他の値は残る。
#[test]
fn the_last_character_comes_from_the_map_beyond_the_plane() {
    let written = |last| CharRange { first: 32, last };
    let map = [(0x20, 3), (0xFFEE, 9), (0xFFFF, 0), (0x2_0089, 12)];
    assert_eq!(super::char_range(written(0xFFFF), &map), written(0xFFEE));
    assert_eq!(super::char_range(written(0xFFFF), &map[..2]), written(0xFFEE));
    assert_eq!(super::char_range(written(0xFFFF), &map[2..]), written(0xFFFF));
    assert_eq!(super::char_range(written(0xFFFF), &[]), written(0xFFFF));
    assert_eq!(super::char_range(written(0xFFEE), &map[..1]), written(0xFFEE));
}

#[test]
fn a_machine_font_is_saved_by_its_name() {
    let font = FontFile { machine: Some("msgothic.ttc".to_owned()), ..gothic() };
    let saved = write(&font);
    assert!(saved.len() < 32, "{} バイト", saved.len());
    assert_eq!(read::<FontFile>(&saved), Err(LoadError::Unlinked), "フォントを渡していない");
    let other = FontFile { machine: Some("meiryo.ttc".to_owned()), ..gothic() };
    assert_eq!(read_with::<FontFile>(&saved, &[&MachineFonts(vec![other.clone()])]), Err(LoadError::Unlinked), "その名前のフォントが無い");
    assert!(read_with::<FontFile>(&saved, &[&MachineFonts(vec![other, font.clone()])]).is_ok_and(|back| back == font));
}

#[test]
fn a_font_of_the_guest_is_saved_with_its_contents() {
    let font = gothic();
    assert!(read::<FontFile>(&write(&font)).is_ok_and(|back| back == font));
}

/// Windows 実機の MessageBox の書体 (Segoe UI) の 11 画素の印字できる ASCII の幅 (空白から `~`) と hdmx が同じ。
#[test]
fn the_device_widths_are_those_of_windows() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    let widths: Vec<u8> = "a@W ".chars().map(|ch| file.device_advance(face, glyph(&file, 0, ch), 11).unwrap()).collect();
    assert_eq!(widths, [6, 11, 11, 3]);
    assert_eq!(file.device_advance(face, glyph(&file, 0, 'a'), 200), None);
}

#[test]
fn the_device_rows_are_those_of_windows() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    // ppem 11 の tmAscent と tmDescent は 11 と 2 (guest/msgbox.golden)。usWin の値からは 12 と 3。
    assert_eq!(file.device_rows(face, 11), Some((11, 2)));
    assert_eq!(file.device_rows(face, 4096), None);
}

/// (platform, encoding, language, 名前の番号, 綴り) の名前表。
fn name_table(records: &[(bool, u16, u16, Vec<u16>)]) -> Vec<u8> {
    let count = u16::try_from(records.len()).unwrap();
    let storage = count.strict_mul(12).strict_add(6);
    let (mut head, mut strings) = (vec![0_u16, count, storage], Vec::new());
    for (windows, language, id, units) in records {
        let platform = if *windows { [3, 1] } else { [1, 0] };
        head.extend(platform);
        head.extend([*language, *id, u16::try_from(units.len().strict_mul(2)).unwrap(), u16::try_from(strings.len()).unwrap()]);
        strings.extend(units.iter().flat_map(|unit| unit.to_be_bytes()));
    }
    head.iter().flat_map(|word| word.to_be_bytes()).chain(strings).collect()
}

/// 名前表の行。
fn any_records() -> impl Strategy<Value = Vec<(bool, u16, u16, Vec<u16>)>> {
    proptest::collection::vec((any::<bool>(), prop_oneof![Just(0x409_u16), Just(0x411), Just(0x40C)], 0..4_u16, proptest::collection::vec(0x41..0x5A_u16, 0..4)), 0..8)
}

proptest! {
    /// 名前表からは、Windows の Unicode の行のうち、頼んだ番号のものだけが、表の順に出る。
    #[test]
    fn spellings_are_the_windows_records_of_the_range(records in any_records(), id in 0..4_u16) {
        let table = name_table(&records);
        let found: Vec<_> = spellings(Reader { bytes: &table }, id..=id).unwrap().into_iter().map(|spelling| (spelling.language, spelling.units)).collect();
        let expected: Vec<_> = records.iter().filter(|(windows, _, known, _)| *windows && *known == id).map(|(_, language, _, units)| (*language, units.clone())).collect();
        prop_assert_eq!(found, expected);
    }

    /// 家族の名前は、番号 1 の綴りを重ねずに並べ、日本語が無ければ英語と同じ。
    #[test]
    fn family_names_are_each_listed_once(records in any_records()) {
        let table = name_table(&records);
        let Some(names) = family_names(Reader { bytes: &table }) else { return Ok(()) };
        let family: Vec<_> = records.iter().filter(|(windows, _, id, _)| *windows && *id == 1).collect();
        prop_assert!(family.iter().all(|(_, _, _, units)| names.every.contains(units)));
        prop_assert!(names.every.iter().enumerate().all(|(at, name)| !names.every[..at].contains(name)));
        if family.iter().all(|(_, language, _, _)| *language != 0x411) {
            prop_assert_eq!(names.japanese, names.english);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// どのグリフと大きさでも、表の答えは互いに合う: 輪郭の無いグリフの設計の輪郭は空で、hdmx の幅があれば命令の幅はそれ。
    #[test]
    fn the_device_tables_agree_with_each_other(glyph in 0..22_000_u16, ppem in 1..300_u32, index in 0..3_usize) {
        let file = gothic();
        let face = &file.faces[index];
        prop_assert_eq!(face.has_strike(ppem), face.strikes.iter().any(|strike| u32::from(*strike) == ppem));
        prop_assert!(!face.draws_plain_outlines(ppem) || !face.has_strike(ppem));
        prop_assert_eq!(face.line_is_em(), face.win_line == u32::from(face.upm));
        if file.has_outline(face, glyph) == Some(false) {
            prop_assert!(file.design_contours(index, glyph).is_none_or(|contours| contours.is_empty()));
        }
        let size = Ppem { wide: ppem, tall: ppem };
        if let Some(width) = file.device_advance(face, glyph, ppem) {
            prop_assert!(ppem <= 255);
            prop_assert_eq!(file.instructed_advance(face, glyph, size), Some(u16::from(width)));
        }
        prop_assert!(file.linear_from(face, glyph).is_none_or(|from| from > 0));
        prop_assert!(file.device_rows(face, ppem).is_none_or(|(above, below)| u32::from(above).strict_add(u32::from(below)) >= ppem / 2));
        prop_assert_eq!(file.is_instructed(face), Some(true));
        prop_assert!(!file.reshapes(face));
    }
}

/// CI の Windows の測定で、自然な測り方の丸めが切り替わる大きさ。
#[test]
fn the_fonts_of_windows_turn_their_programs_off_below_9_pixels() {
    let off = |name: &str, ppem: u16| {
        let file = FontFile::parse(&sake_testkit::machine_font(name).unwrap()).unwrap();
        file.inhibits_instructions(&file.faces[0], ppem).unwrap()
    };
    for name in ["segoeui.ttf", "micross.ttf", "meiryo.ttc"] {
        assert_eq!([off(name, 8), off(name, 9)], [true, false], "{name}");
    }
    assert_eq!([off("msgothic.ttc", 8), off("msgothic.ttc", 255), off("msgothic.ttc", 256)], [false, false, true]);
}

#[test]
fn glyphs_without_instructions_are_plain() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    assert_eq!(file.is_plain_glyph(face, glyph(&file, 0, ' ')), Some(true));
    assert_eq!(file.is_plain_glyph(face, glyph(&file, 0, 'o')), Some(false));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Segoe UI のどのグリフも調べられ、命令の無いグリフは命令を実行しても送り幅が比例の値を丸めたまま。
    #[test]
    fn a_plain_glyph_keeps_the_rounded_advance(glyph in 0u16..600, ppem in 9u16..=40) {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        prop_assert_eq!(file.inhibits_instructions(face, ppem), Some(false));
        if file.is_plain_glyph(face, glyph) == Some(true) {
            let mut machine = file.machine(face, Ppem { wide: u32::from(ppem), tall: u32::from(ppem) }, Set::Whole, Raster::Bilevel).unwrap();
            file.fitted_glyph(face, &mut machine, glyph, 0).unwrap();
            let units = u64::from(face.advances[usize::from(glyph)]);
            let twice = units.strict_mul(u64::from(ppem)).strict_mul(2).strict_add(u64::from(face.upm));
            let pixels = twice.strict_div(u64::from(face.upm).strict_mul(2));
            prop_assert!(i64::from(machine.advance().unwrap()).abs_diff(i64::try_from(pixels).unwrap()) <= 1);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// ClearType の実行の送り幅は白黒の描画の送り幅で、輪郭は送り幅の始まりから送り幅の近くまでに収まる。
    #[test]
    fn a_cleartype_glyph_keeps_the_instructed_advance(code in 0x21u32..=0x7E, ppem in prop_oneof![Just(11u32), Just(13), Just(16), Just(19)]) {
        let file = FontFile::parse(&sake_testkit::machine_font("micross.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let (_, glyph) = *face.cmap.iter().find(|(known, _)| *known == code).unwrap();
        let size = Ppem { wide: ppem, tall: ppem };
        let hinted = file.cleartype_hinted(face, glyph, size, super::hinted::Stroke::Plain).unwrap();
        prop_assert_eq!(Some(hinted.advance), file.instructed_advance(face, glyph, size).map(i32::from));
        let limit = i64::from(hinted.advance).saturating_add(2).saturating_mul(64);
        prop_assert!(hinted.contours.iter().flatten().all(|point| point.x >= -128 && point.x <= limit), "{:?}", hinted.contours);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 字の幅を測る実行は、白黒と ClearType で輪郭の数と点の数が同じで、点は em の二倍の幅に収まる。
    #[test]
    fn a_measured_outline_has_the_same_shape_in_both_runs(code in 0x21u32..=0x7E, ppem in 8u32..=24) {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let (_, glyph) = *face.cmap.iter().find(|(known, _)| *known == code).unwrap();
        let size = Ppem { wide: ppem, tall: ppem };
        let plain = file.fitted(face, glyph, size, super::hinted::Run::Bilevel).unwrap();
        let clear = file.fitted(face, glyph, size, super::hinted::Run::ClearType).unwrap();
        prop_assert_eq!(plain.iter().map(Vec::len).collect::<Vec<_>>(), clear.iter().map(Vec::len).collect::<Vec<_>>());
        let em = i64::from(ppem).saturating_mul(64);
        prop_assert!(plain.iter().chain(&clear).flatten().all(|point| point.x >= em.saturating_neg() && point.x <= em.saturating_mul(2)));
    }
}
