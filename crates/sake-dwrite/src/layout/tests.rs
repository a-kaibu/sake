//! レイアウトの計算の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwrange.golden) の出力から写した。

use super::super::format::Spacing;
use super::breaks::{After, Class, breaks, class_of};
use super::compositions::composed;
use super::grains::grains;
use super::justify::{Seat, Stretch, justified, stretch_of};
use super::levels::{depth, turned};
use super::marks::is_mark;
use super::place::{Across, Rise, bounds, left_of, rows, top_of};
use super::scripts::script_of;
use super::shelf::{Shelf, Word};
use super::snap::Grid;
use super::spans::{Extent, Span, Spans};
use super::wrap::{Cluster, Role, Wrapping, lines};
use sake::guest::Va;
use sake::run::CodePage;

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
        Cluster { width, length: 1, role, wraps, forced: false }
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

/// 幅を超えて単語を割らないまとまりが必ず折り返すなら、続く空白は次の行 (guest/dwinline.golden の glued)。
#[test]
fn a_forced_break_leaves_the_blanks_behind() {
    let plain = |role, width, forced| Cluster { width, length: 1, role, wraps: forced || role == Role::Space, forced };
    let clusters = [plain(Role::Plain, 8.0, false), plain(Role::Plain, 40.0, true), plain(Role::Space, 8.0, false), plain(Role::Plain, 8.0, false)];
    let made = lines(&clusters, 16.0, Wrapping::Whole, 64.0, |_| false);
    assert_eq!(made.iter().map(|line| line.clusters).collect::<Vec<_>>(), [2, 2]);
}

/// 幅を超える単語が改行で終わるなら、続く空白は次の行 (guest/dwinline.golden の hard)。
#[test]
fn a_newline_leaves_the_blanks_behind() {
    let made = lines(&clusters("abn_cd"), 8.0, Wrapping::Whole, 64.0, |_| false);
    assert_eq!(made.iter().map(|line| line.clusters).collect::<Vec<_>>(), [3, 1, 2]);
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

/// guest/dwlines.golden の aligned の、幅 50 の箱の中の幅 40 と空白 8 の行。右から読む両端揃えの広がらない行は右に揃う (guest/dwseams.golden の gaps=3)。
#[test]
fn lines_are_aligned_in_the_box() {
    let lefts = |backward| [0, 1, 2, 3].map(|alignment| left_of((40.0, 48.0), 50.0, alignment, backward));
    assert_eq!(lefts(false), [0.0, 10.0, 5.0, 0.0]);
    assert_eq!(lefts(true), [2.0, -8.0, -3.0, 2.0]);
    assert_eq!([0, 1, 2].map(|alignment| top_of(48.0, 100.0, alignment)), [0.0, 52.0, 26.0]);
    let most = bounds(&[Across { left: -0.0, width: 40.0, whole: 48.0 }, Across { left: 3.0, width: 44.0, whole: 44.0 }]);
    assert_eq!((most.left.to_bits(), most.width, most.whole), (0x8000_0000, 44.0, 48.0));
    // 初めに揃う行の 0 は -0、余りを分けた 0 は +0 (guest/dwinline.golden の tall 2)。
    assert_eq!(left_of((40.0, 40.0), 40.0, 0, false).to_bits(), 0x8000_0000);
    assert_eq!(left_of((40.0, 40.0), 40.0, 1, false).to_bits(), 0);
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

/// 区画の中の位置は、置いた番地を足した番地になる。奇数個の単位の後ろは 0 で埋まる。
#[test]
fn places_follow_the_base() -> Result<(), &'static str> {
    let mut shelf = Shelf::default();
    let units = shelf.put_units(&[0x61, 0x62, 0x63]).ok_or("単位の並び")?;
    let words = shelf.put(&[Word::Value(7), Word::Place(units)]).ok_or("語の並び")?;
    let base = Va::new(0x1000);
    assert_eq!((units.based(base), units.unit(2).map(|unit| unit.based(base)), words.based(base), shelf.size()), (0x1000, Some(0x1004), 0x1008, Some(16)));
    assert_eq!(shelf.based(base), [0x61, 0, 0x62, 0, 0x63, 0, 0, 0, 7, 0, 0, 0, 0, 0x10, 0, 0]);
    Ok(())
}

/// 下線のずれは画素に揃い、小さい字で 0 に丸まるときは一画素になる (guest/dwruled.golden の small)。
#[test]
fn underlines_stay_below_the_baseline() {
    let at = |pixels: f32, depth: f32| Grid { pixels: pixels.to_bits(), matrix: [1.0, 0.0, 0.0, 1.0, 0.5, 0.25].map(f32::to_bits) }.sunk(depth);
    assert_eq!([at(1.0, 0.133), at(1.0, 0.465), at(1.0, 1.0625), at(1.0, 1.59), at(2.0, 0.1)], [1.0, 1.0, 1.0, 2.0, 0.5]);
    assert_eq!([at(1.0, 0.0), at(0.0, 0.133)], [0.0, 0.133]);
}

/// 基線は、軸に沿う変換なら写した先の画素の境に揃い、他の変換と 0 より大きくない倍率では動かない (guest/dwdraw.golden の scaled と moved)。
#[test]
fn baselines_land_on_whole_pixels() {
    let line = f32::from_bits(0x4137_1333);
    let at = |pixels: f32, matrix: [f32; 6]| Grid { pixels: pixels.to_bits(), matrix: matrix.map(f32::to_bits) }.snapped(line).to_bits();
    let plain = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    assert_eq!([1.0, 1.25, 2.0, 0.0, -1.0, f32::NAN].map(|pixels| at(pixels, plain)), [0x4130_0000, 0x4133_3333, 0x4138_0000, 0x4137_1333, 0x4137_1333, 0x4137_1333]);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, 1.0, 0.25, 0.3]), 0x413B_3333);
    assert_eq!(at(1.0, [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]), 0x4138_0000);
    assert_eq!(at(1.0, [0.0, 1.0, -1.0, 0.0, 0.0, 0.3]), 0x4130_0000);
    assert_eq!(at(1.0, [1.0, 0.5, 0.0, 1.0, 0.0, 0.0]), 0x4137_1333);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]), 0x4137_1333);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, -1.0, 0.0, 0.3]), 0x4134_CCCD);
    assert_eq!(at(1.0, [1.0, 0.0, f32::from_bits(0x3300_0000), 1.0, 0.0, 0.0]), 0x4130_0000);
    let halves = [14.5, 15.5, -0.5, -1.5, -2.5].map(|y: f32| Grid { pixels: 1f32.to_bits(), matrix: plain.map(f32::to_bits) }.snapped(y));
    assert_eq!(halves, [15.0, 16.0, 0.0, -1.0, -2.0]);
    assert_eq!(Grid { pixels: 1.25_f32.to_bits(), matrix: plain.map(f32::to_bits) }.snapped(16.4).to_bits(), 0x4186_6667);
}
