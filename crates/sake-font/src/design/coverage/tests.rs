use proptest::prelude::*;

use super::{Colors, merged};
use crate::sysface::FontFile;

fn font(name: &str) -> FontFile {
    FontFile::parse(sake_testkit::machine_font(name).unwrap()).unwrap()
}

/// GSUB の縦書きの特徴を持つ MS Gothic だけが真。
#[test]
fn vertical_variants_need_a_vertical_feature() {
    assert_eq!(font("msgothic.ttc").vertical_variants(0), Some(true));
    assert_eq!(font("verdana.ttf").vertical_variants(0), Some(false));
    assert_eq!(font("verdana.ttf").vertical_variants(1), None);
}

/// Verdana の目録の、`name` の表の札を `tag` に書き換えた書体。
fn renamed(renames: &[([u8; 4], [u8; 4])]) -> FontFile {
    let mut bytes = sake_testkit::machine_font("verdana.ttf").unwrap().to_vec();
    let count = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    for record in bytes[12..].as_chunks_mut::<16>().0.iter_mut().take(count) {
        if let Some((_, tag)) = renames.iter().find(|(from, _)| record.starts_with(from)) {
            record[..4].copy_from_slice(tag);
        }
    }
    FontFile::parse(&bytes).unwrap()
}

/// 色の表の無い書体は、色の書体でなく配色も無い。
#[test]
fn a_font_without_color_tables_has_no_palettes() {
    assert_eq!(font("verdana.ttf").colors(0), Some(Colors::default()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 配色の数と色の数は CPAL の欄で、色の書体には COLR も要る。
    #[test]
    fn colors_follow_the_palette_table(layered: bool) {
        let table = font("verdana.ttf").table(0, *b"prep").unwrap().to_vec();
        let word = |at: usize| u16::from_be_bytes([table[at], table[at.wrapping_add(1)]]);
        let other = if layered { *b"COLR" } else { *b"fpgm" };
        let colored = renamed(&[(*b"prep", *b"CPAL"), (*b"fpgm", other)]).colors(0);
        prop_assert_eq!(colored, Some(Colors { colored: layered, palettes: word(4), entries: word(2) }));
    }

    /// 縦の字形は GSUB があって特徴があるときだけ。
    #[test]
    fn vertical_variants_follow_the_feature_list(which in 0_usize..2, removed: bool) {
        let name = ["verdana.ttf", "msgothic.ttc"][which];
        let file = if removed && which == 0 { renamed(&[(*b"GSUB", *b"gsub")]) } else { font(name) };
        prop_assert_eq!(file.vertical_variants(0), Some(which == 1));
    }

    /// 範囲の中の符号位置が、グリフを持つ符号位置。
    #[test]
    fn the_ranges_hold_exactly_the_mapped_characters(point in 0_u32..0x2_0000, which in 0_usize..2) {
        let file = font(["verdana.ttf", "msgothic.ttc"][which]);
        let ranges = file.unicode_ranges(0).unwrap();
        let held = ranges.iter().any(|&(first, last)| (first..=last).contains(&point));
        prop_assert_eq!(held, file.glyph(0, point).unwrap() != 0);
    }

    /// まとめた範囲は順で隣り合わず、覆う符号位置は元の範囲の和。
    #[test]
    fn merged_ranges_cover_the_same_points(runs in proptest::collection::vec((0_u32..60, 0_u32..6), 0..12)) {
        let runs: Vec<(u32, u32)> = runs.into_iter().map(|(first, length)| (first, first.saturating_add(length))).collect();
        let joined = merged(runs.clone());
        prop_assert!(joined.windows(2).all(|pair| pair[0].1.saturating_add(1) < pair[1].0));
        for point in 0..70 {
            let inside = |list: &[(u32, u32)]| list.iter().any(|&(first, last)| (first..=last).contains(&point));
            prop_assert_eq!(inside(&joined), inside(&runs));
        }
    }
}
