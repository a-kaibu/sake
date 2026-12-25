//! レイアウトの計算の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwrange.golden) の出力から写した。

use super::super::format::Spacing;
use super::justify::{Seat, Stretch, justified, stretch_of};
use super::place::{Across, Rise, bounds, left_of, rows, top_of};
use super::shelf::{Shelf, Word};
use super::snap::Grid;
use super::spans::{Extent, Span, Spans};
use sake::guest::Va;
use sake::run::CodePage;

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
