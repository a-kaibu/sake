//! レイアウトの計算の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwrange.golden) の出力から写した。

use super::super::format::Spacing;
use super::breaks::{After, Class, breaks, class_of};
use super::compositions::composed;
use super::glyphs::{Glyph, is_mark, shaped};
use super::grains::grains;
use super::justify::{Seat, Stretch, justified, stretch_of};
use super::levels::{depth, turned};
use super::place::{Across, Rise, bounds, left_of, rows, top_of};
use super::scripts::script_of;
use super::spans::{Extent, Span, Spans};
use super::wrap::{Cluster, Role, Wrapping, lines};
use crate::run::CodePage;

/// dwlines の words・marks・kinsoku の並びの一部の折り返しは、測ったまとまりの印と同じ。
#[test]
fn breaks_follow_the_measured_lines() {
    let wraps = |classes: &[Class]| breaks(classes).iter().map(|after| u8::from(*after != After::May)).collect::<Vec<_>>();
    assert_eq!(wraps(&[Class::Al, Class::Sp, Class::Al]), [0, 1, 1]);
    assert_eq!(wraps(&[Class::Op, Class::Al, Class::Cp, Class::Hy, Class::Al, Class::Sy, Class::Al, Class::Is, Class::Sp]), [0, 0, 0, 1, 0, 1, 0, 0, 1]);
    assert_eq!(wraps(&[Class::Op, Class::Id, Class::Id, Class::Cl, Class::Cl, Class::Ns, Class::Ns]), [0, 1, 0, 0, 0, 0, 1]);
    assert_eq!(breaks(&[Class::Al, Class::Cr, Class::Lf, Class::Al, Class::Bk]), [After::May, After::May, After::Must, After::May, After::Must]);
    assert_eq!(wraps(&[Class::Ri, Class::Ri, Class::Ri, Class::Ri, Class::Cm]), [0, 1, 0, 0, 1]);
    assert_eq!(breaks(&[]), []);
}

/// 表の範囲の端の文字と、表に無い文字の分類。
#[test]
fn classes_come_from_the_table() {
    let points = [0x0A, 0x20, 0x28, 0x3042, 0x3063, 0x61, 0x200B, 0x1_F1E6, 0xAC00, 0x1100, 0xFFFD, 0xFFFE, 0xFFFF, 0x1_0000, 0x10_FFFF];
    assert_eq!(points.map(class_of), [Class::Lf, Class::Sp, Class::Op, Class::Id, Class::Ns, Class::Al, Class::Zw, Class::Ri, Class::Id, Class::Jl, Class::Al, Class::Wj, Class::Wj, Class::Al, Class::Al]);
}

/// 役目の文字の並びのまとまり: `a` は幅 8 の字、`_` は折り返せる空白、`>` はタブ、`r` は CR、`n` は改行、`-` は折り返せる幅 0 のハイフン。
fn clusters(text: &str) -> Vec<Cluster> {
    let one = |letter| {
        let (role, wraps, width) = match letter {
            '_' => (Role::Space, true, 8.0),
            '>' => (Role::Tab, true, 0.0),
            'r' => (Role::Return, false, 0.0),
            'n' => (Role::Newline, true, 0.0),
            '-' => (Role::SoftHyphen, true, 0.0),
            _ => (Role::Plain, false, 8.0),
        };
        Cluster { width, length: 1, role, wraps }
    };
    let mut made: Vec<Cluster> = text.chars().map(one).collect();
    if let Some(last) = made.last_mut() {
        last.wraps = true;
    }
    made
}

/// dwlines の words・spaces・crlf・tabs の行の長さ・後ろの空白・改行と幅。
/// guest/dwlines.golden の pair・combined・crlf の、まとまりの長さと印。
#[test]
fn grains_join_marks_to_their_base() {
    let shown = |text: &[u16]| grains(text, &[]).iter().map(|grain| (grain.length, grain.role, grain.wraps, grain.points.len())).collect::<Vec<_>>();
    let pair = [(1, Role::Plain, true, 1), (2, Role::Plain, true, 1), (1, Role::Plain, false, 1), (1, Role::Space, true, 1), (1, Role::Plain, false, 1), (1, Role::Space, false, 1), (1, Role::Plain, true, 1)];
    assert_eq!(shown(&[0x61, 0xD842, 0xDF9F, 0x62, 0x3000, 0x3042, 0xA0, 0x63]), pair);
    let combined = [(2, Role::Plain, true, 2), (2, Role::Plain, false, 2), (1, Role::Plain, true, 1), (2, Role::Plain, false, 2), (1, Role::Plain, true, 1), (1, Role::Plain, false, 1), (1, Role::Plain, true, 1)];
    assert_eq!(shown(&[0x304B, 0x3099, 0x65, 0x301, 0x200B, 0x78, 0x200D, 0x79, 0xFF76, 0xFF9E]), combined);
    let ended = [(1, Role::Plain, false, 1), (1, Role::Return, false, 1), (1, Role::Newline, true, 1), (1, Role::Tab, false, 1), (1, Role::SoftHyphen, false, 1), (1, Role::Newline, true, 1)];
    assert_eq!(shown(&[0x61, 0x0D, 0x0A, 0x09, 0xAD, 0x0D]), ended);
    assert_eq!(shown(&[]), []);
    let split: Vec<_> = grains(&[0x61, 0x591, 0x301, 0x62], &[0, 1, 3]).iter().map(|grain| (grain.length, grain.wraps)).collect();
    assert_eq!(split, [(1, false), (2, false), (1, true)]);
}

#[test]
fn lines_follow_the_measured_rules() {
    let shown = |text: &str, width: f32, wrapping| lines(&clusters(text), width, wrapping, 64.0, |_| false).iter().map(|line| (line.length, line.trailing, line.newline)).collect::<Vec<_>>();
    let words = "aaaaa_aaaaa_aaa";
    assert_eq!(shown(words, 50.0, Wrapping::Word), [(6, 1, 0), (6, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Word), [(4, 0, 0), (2, 1, 0), (4, 0, 0), (2, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Whole), [(6, 1, 0), (6, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Character), [(4, 0, 0), (4, 0, 0), (4, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Never), [(15, 0, 0)]);
    assert_eq!(shown("__a___a__", 0.0, Wrapping::Word), [(2, 2, 0), (4, 3, 0), (3, 2, 0)]);
    assert_eq!(shown("a_rnarn", 100.0, Wrapping::Word), [(4, 3, 2), (3, 2, 2), (0, 0, 0)]);
    assert_eq!(shown("", 0.0, Wrapping::Word), [(0, 0, 0)]);
    let last = |text: &str, width: f32, wrapping| lines(&clusters(text), width, wrapping, 64.0, |range| range.start == 0).iter().map(|line| line.length).collect::<Vec<_>>();
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Word), [7, 3]);
    assert_eq!(last("ab_cde__fg", 21.0, Wrapping::Whole), [3, 5, 2]);
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Character), [6, 4]);
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Never), [10]);
    let tabbed = lines(&clusters("a>aa>>a"), 1000.0, Wrapping::Word, 64.0, |_| false);
    assert_eq!(tabbed.iter().map(|line| (line.length, line.trailing, line.width.to_bits())).collect::<Vec<_>>(), [(7, 0, 200.0f32.to_bits())]);
}

/// 任意の順の範囲の変更は、位置ごとの配列への変更と同じ。
#[test]
fn spans_match_a_plain_array() {
    let (mut spans, mut plain) = (Spans::new(0u32), [0u32; 12]);
    let mut seed = 1u32;
    for _ in 0..2000 {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        let [_, a, b, c] = seed.to_le_bytes();
        let (first, length, value) = (a % 12, b % 6, u32::from(c % 3));
        let extent = Extent::new(u32::from(first), u32::from(length));
        spans.change(extent.unwrap(), |known| *known = value);
        for at in plain.iter_mut().skip(usize::from(first)).take(usize::from(length)) {
            *at = value;
        }
        let all = spans.all();
        assert!(all.windows(2).all(|pair| pair[0].end == pair[1].first && pair[0].value != pair[1].value));
        assert_eq!((all.first().map(|span| span.first), all.last().map(|span| span.end)), (Some(0), Some(u32::MAX)));
        for (position, value) in (0u32..).zip(&plain) {
            let Span { value: found, first, end } = spans.at(position);
            assert!(found == value && first <= position && position < end);
        }
    }
    assert_eq!(Extent::new(5, u32::MAX), None);
}

/// guest/dwjustcl.golden の、広げた行と縮めた行の幅とずらし。
#[test]
fn leftovers_are_split_by_the_measured_rules() {
    let shown = |stretches: &[Stretch], slack: f32| {
        let seats: Vec<Seat> = stretches.iter().map(|stretch| Seat { stretch: *stretch, size: 16.0 }).collect();
        justified(&seats, slack).iter().map(|edges| (edges.before, edges.after)).collect::<Vec<_>>()
    };
    let (space, block, other, wide) = (Stretch::Space, Stretch::Block, Stretch::Discrete, Stretch::Wide);
    assert_eq!(shown(&[other, other, space, other, other], 21.0), [(0.0, 2.0), (2.0, 2.0), (0.0, 9.0), (2.0, 2.0), (2.0, 0.0)]);
    assert_eq!(shown(&[block, other], 21.0), [(0.0, 19.0), (2.0, 0.0)]);
    assert_eq!(shown(&[other, block, block], 21.0), [(0.0, 2.0), (6.333_333, 6.333_333), (6.333_333, 0.0)]);
    assert_eq!(shown(&[block, wide, other], 14.75), [(0.0, 12.75), (0.0, 0.0), (2.0, 0.0)]);
    assert_eq!(shown(&[other, wide, space, other], -100.0), [(0.0, -0.5), (0.0, -4.0), (0.0, -4.0), (-0.5, 0.0)]);
    let kana = shown(&[block, block, other], 5.0);
    assert_eq!(kana.iter().map(|(before, _)| before.to_bits()).collect::<Vec<_>>(), [0, 0x3FD5_5555, 0x3480_0000]);
    assert_eq!(shown(&[], 5.0), []);
    assert_eq!(shown(&[space], 5.0), [(0.0, 0.0)]);
}

/// guest/dwjustset.golden の、組の初めと終わりの文字の広がり方。
#[test]
fn every_character_has_its_measured_stretch() {
    let shown = [0x20, 0xA0, 0x3042, 0x4E00, 0x21, 0x7E, 0x3000, 0x7F, 0x305, 0x9, 0xA, 0x301, 0x205F, 0x10_FFFF].map(|point| stretch_of(CodePage::Western, point));
    let [space, block, other, wide, fixed] = [Stretch::Space, Stretch::Block, Stretch::Discrete, Stretch::Wide, Stretch::Fixed].map(Some);
    assert_eq!(shown, [space, space, block, block, other, other, wide, fixed, fixed, None, None, None, None, None]);
    assert_eq!(stretch_of(CodePage::Western, u32::MAX), None);
    assert_eq!([CodePage::Western, CodePage::Japanese].map(|page| stretch_of(page, 0x17D3)), [None, block]);
}

/// guest/dwspacing.golden の、MS ゴシックの大きさ 16 の行の間隔。
#[test]
fn rows_follow_the_measured_spacing() {
    let rise = Rise { ascent: 13.75, descent: 2.25 };
    let taller = Rise { ascent: 20.625, descent: 3.375 };
    let spacing = |method, height: f32, baseline: f32, leading: f32| Spacing::of([method, height.to_bits(), baseline.to_bits(), leading.to_bits(), 0]);
    let shown = |rises: &[Rise], spacing, limit| rows(rises, spacing, limit).iter().map(|row| (row.height, row.baseline, row.before, row.after, row.shown)).collect::<Vec<_>>();
    assert_eq!(shown(&[rise, rise.with(taller)], spacing(0, 0.0, 0.0, 0.0), None), [(16.0, 13.75, 0.0, 0.0, true), (24.0, 20.625, 0.0, 0.0, true)]);
    assert_eq!(shown(&[rise], spacing(1, 30.0, 20.0, 0.5), None), [(30.0, 20.0, 0.0, 0.0, true)]);
    assert_eq!(shown(&[rise], spacing(2, 0.5, 0.75, 0.5), None), [(8.0, 8.031_25, -2.281_25, -2.281_25, true)]);
    let hidden = (0.0, 0.0, 0.0, 0.0, false);
    assert_eq!(shown(&[taller, rise, rise], spacing(0, 0.0, 0.0, 0.0), Some(20.0)), [(24.0, 20.625, 0.0, 0.0, true), hidden, hidden]);
}

/// guest/dwlines.golden の aligned の、幅 50 の箱の中の幅 40 と空白 8 の行。
#[test]
fn lines_are_aligned_in_the_box() {
    let lefts = |backward| [0, 1, 2, 3].map(|alignment| left_of((40.0, 48.0), 50.0, alignment, backward));
    assert_eq!(lefts(false), [0.0, 10.0, 5.0, 0.0]);
    assert_eq!(lefts(true), [2.0, -8.0, -3.0, -8.0]);
    assert_eq!([0, 1, 2].map(|alignment| top_of(48.0, 100.0, alignment)), [0.0, 52.0, 26.0]);
    let most = bounds(&[Across { left: 0.0, width: 40.0, whole: 48.0 }, Across { left: 3.0, width: 44.0, whole: 44.0 }]);
    assert_eq!((most.left.to_bits(), most.width, most.whole), (0x8000_0000, 44.0, 48.0));
}

/// 数の並びのビッグエンディアンのバイト列。
fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// 特徴 `tag` ごとの一つの置き換え `(種類, 部分の表)` を持つ GSUB の表。
fn substitutions(lookups: &[([u8; 4], u16, &[u16])]) -> Vec<u8> {
    let count = u16::try_from(lookups.len()).expect("少ない");
    let (mut records, mut features) = (Vec::new(), Vec::new());
    for (index, (tag, _, _)) in (0_u16..).zip(lookups) {
        records.extend_from_slice(tag);
        records.extend(words(&[count.strict_add(index).strict_mul(6).strict_add(2)]));
        features.extend(words(&[0, 1, index]));
    }
    let mut list = Vec::new();
    let mut offsets = Vec::new();
    for (_, kind, part) in lookups {
        offsets.push(count.strict_mul(2).strict_add(2).strict_add(u16::try_from(list.len()).expect("小さい")));
        list.extend(words(&[*kind, 0, 1, 8]));
        list.extend(words(part));
    }
    let start = count.strict_add(1).strict_mul(12);
    [words(&[1, 0, 10, 10, start, count]), records, features, words(&[count]), words(&offsets), list].concat()
}

/// 書体の表のとおりに、続くグリフは一つに、一つのグリフは続くグリフに替わり、元の文字の数の和は変わらない。
#[test]
fn letters_are_joined_and_split() {
    let shown = |table: &[u8], glyphs: &[u16]| shaped(table, glyphs).map(|run| run.iter().map(|Glyph { glyph, points }| (*glyph, *points)).collect::<Vec<_>>());
    let ligature = [1, 8, 1, 14, 1, 1, 5, 1, 4, 9, 3, 6, 7];
    let split = [1, 8, 1, 14, 1, 1, 9, 2, 20, 21];
    let table = substitutions(&[(*b"liga", 2, &split), (*b"ccmp", 4, &ligature)]);
    assert_eq!(shown(&table, &[5, 6, 7, 5, 6]), Some(vec![(20, 3), (21, 0), (5, 1), (6, 1)]));
    let moved = substitutions(&[(*b"liga", 1, &[1, 6, 10, 2, 1, 5, 7, 0])]);
    assert_eq!(shown(&moved, &[4, 5, 7, 8]), Some(vec![(4, 1), (15, 1), (17, 1), (8, 1)]));
    let chosen = substitutions(&[(*b"liga", 1, &[2, 10, 2, 30, 31, 1, 2, 5, 6])]);
    assert_eq!(shown(&chosen, &[6, 5]), Some(vec![(31, 1), (30, 1)]));
    assert_eq!(shown(&substitutions(&[(*b"kern", 9, &[])]), &[5]), Some(vec![(5, 1)]));
    assert_eq!(shown(&substitutions(&[(*b"liga", 9, &[1, 6, 0, 1, 1, 5])]), &[5]), None);
    assert_eq!(shown(&table[..table.len() - 2], &[5, 6, 7]), None);
}

/// 記号は書いた順に合成し、異体字の選択は飛ばす。一つでも合成できない記号や、仮名は合成しない。
#[test]
fn marks_are_composed_in_order() {
    let rows: [(&[u32], Option<u32>); 9] = [
        (&[0x65, 0x301], Some(0xE9)),
        (&[0x75, 0x308, 0x301], Some(0x1D8)),
        (&[0x75, 0x301, 0x308], None),
        (&[0x65, 0xFE00, 0x301], Some(0xE9)),
        (&[0x65, 0x200D, 0x301], None),
        (&[0x65, 0xFE00], None),
        (&[0x304B, 0x3099], None),
        (&[0xA8, 0x301], None),
        (&[], None),
    ];
    for (points, made) in rows {
        assert_eq!(composed(points), made, "{points:x?}");
    }
}

/// 用字系の決まる文字と決まらない文字。
#[test]
fn scripts_come_from_the_table() {
    let same = |a: u32, b: u32| script_of(a).is_some() && script_of(a) == script_of(b);
    assert!(same(0x61, 0xE9) && same(0x410, 0x483) && same(0x3042, 0x3046) && same(0x4E00, 0x3005) && same(0x1_0400, 0x1_044F));
    assert!(!same(0x61, 0x3B1) && !same(0x3042, 0x30A2) && !same(0x61, 0x483));
    assert_eq!([0x00, 0x20, 0x31, 0xD7, 0x301, 0x3099, 0x30FC, 0xFE00, 0x378, 0x10_FFFF].map(script_of), [None; 10]);
}

/// 結合する記号は、前の用字系と違えば別のまとまりになり、段落に用字系の決まる文字が在るかはまとまりの全てに付く。
#[test]
fn a_paragraph_settles_its_script() {
    let shown = |text: &[u16]| grains(text, &[]).iter().map(|grain| (grain.length, grain.settled)).collect::<Vec<_>>();
    assert_eq!(shown(&[0x61, 0x483, 0x301]), [(1, true), (2, true)]);
    assert_eq!(shown(&[0x31, 0x483, 0x430, 0x484]), [(2, true), (2, true)]);
    assert_eq!(shown(&[0x31, 0x301, 0x0D, 0x0A, 0x31, 0x61]), [(2, false), (1, false), (1, false), (1, true), (1, true)]);
}

/// GDEF のグリフの組の、並びの形と範囲の形。
#[test]
fn marks_are_read_from_their_table() {
    let table = |classes: &[u16]| [1, 0, 6].iter().chain(classes).flat_map(|word| word.to_be_bytes()).collect::<Vec<u8>>();
    let listed = table(&[1, 10, 3, 1, 3, 2]);
    assert_eq!([9, 10, 11, 12, 13].map(|glyph| is_mark(&listed, glyph)), [false, false, true, false, false].map(Some));
    let ranged = table(&[2, 2, 5, 6, 3, 8, 9, 1]);
    assert_eq!([4, 5, 6, 7, 8].map(|glyph| is_mark(&ranged, glyph)), [false, true, true, false, false].map(Some));
    assert_eq!((is_mark(&[0, 1, 0, 0, 0, 0], 3), is_mark(&[0, 1, 0, 0], 3), is_mark(&table(&[2, 1]), 3)), (Some(false), None, None));
}

/// 右から読む文章の空白は、字に挟まれれば左から、行の終わりと区切りの外では右から並ぶ。
#[test]
fn blanks_turn_outside_the_letters() {
    let shown = |text: &str, lines: &[usize]| {
        let clusters: Vec<(u32, Role)> = text.chars().map(|letter| (u32::from(letter), if letter == ' ' { Role::Space } else { Role::Plain })).collect();
        let turned = turned(&clusters, lines)?;
        Some((turned.iter().map(|turned| if *turned { 'r' } else { 'l' }).collect::<String>(), depth(&turned, lines)))
    };
    let made = |sides: &str, depth: u32| Some((sides.to_owned(), depth));
    assert_eq!(shown("a b\tc\td", &[7]), made("lllrlrl", 5));
    assert_eq!(shown("a b\t  c ", &[2, 7]), made("lrlrrrlr", 4));
    assert_eq!(shown(" a 1 2 ", &[7]), made("rlllllr", 3));
    assert_eq!(shown(" \na", &[2, 1]), made("rrl", 1));
    assert_eq!((shown("1a", &[2]), shown("a,b", &[3]), shown("\u{5d0}", &[1])), (None, None, None));
    assert_eq!(shown("", &[0]), made("", 1));
}
