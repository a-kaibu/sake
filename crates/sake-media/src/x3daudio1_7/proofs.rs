//! 話者の配置と行列の欄の番号の性質。値の計算は guest/x3dplace.golden と guest/x3dscene.golden が確かめる。

use super::calculate::low_channel;
use super::layout::{Speakers, row, speakers, spread_rows, spreads};
use super::scene::Settings;

/// SPEAKER_FRONT_CENTER。
const CENTER: u32 = 0x4;
/// SPEAKER_LOW_FREQUENCY。
const LOW: u32 = 0x8;

/// 任意の配置と、中央を使わないかの組。中央を使わないのは、正面の左右と中央の話者のある配置だけ。
fn placed() -> (u32, bool) {
    let (mask, centerless): (u32, bool) = (kani::any(), kani::any());
    kani::assume(!centerless || mask & 0x7 == 0x7);
    (mask, centerless)
}

/// 範囲: 全ての 32 ビットの配置と、中央を使わないか。方位の数は低音と使わない中央を除いた話者の数。
#[kani::proof]
#[kani::unwind(1)]
fn x3d_speakers() {
    let (mask, centerless) = placed();
    match speakers(mask, centerless) {
        Speakers::Center => assert_eq!(mask, CENTER),
        Speakers::Around([]) => {}
        Speakers::Around(around) => {
            let silent = (mask & LOW).count_ones() + u32::from(centerless);
            assert_eq!(around.len(), usize::try_from(mask.count_ones() - silent).unwrap());
            assert_eq!(around.get(2) == Some(&0), mask & CENTER != 0 && !centerless);
        }
    }
}

/// 範囲: 知っている全ての配置と、中央を使わないかと、二つの話者の番号。行は番号の順に増え、低音と使わない中央の行に当たらない。
#[kani::proof]
#[kani::unwind(1)]
fn x3d_rows() {
    let (mask, centerless) = placed();
    let Speakers::Around(around) = speakers(mask, centerless) else { return };
    let (index, other): (u32, u32) = (kani::any(), kani::any());
    let count = u32::try_from(around.len()).unwrap();
    kani::assume(index < other && other < count);
    let low = low_channel(mask);
    let of = |index| row(index, mask, centerless, low != u32::MAX);
    let (near, far) = (of(index), of(other));
    assert!(near < far && far < mask.count_ones());
    assert!(spreads(low, centerless, near) && spreads(low, centerless, far));
}

/// 範囲: 全ての 32 ビットの配置と、中央を使わないか。均す行の数が、一行ずつ数えた数と同じ。
#[kani::proof]
#[kani::unwind(33)]
fn x3d_spread_rows() {
    let (mask, centerless) = placed();
    let (rows, low) = (mask.count_ones(), low_channel(mask));
    let mut count = 0;
    for row in 0..32 {
        if row < rows && spreads(low, centerless, row) {
            count += 1;
        }
    }
    assert_eq!(spread_rows(rows, low, centerless), count);
}

/// 範囲: 64 までの行と列の行列の二つの欄と、全ての番地。欄が違えば番地も違う。
#[kani::proof]
#[kani::unwind(1)]
fn x3d_cell() {
    let (matrix, from, to): (u32, u8, u8) = (kani::any(), kani::any(), kani::any());
    let settings = Settings { at: kani::any(), matrix, from: u32::from(from), to: u32::from(to) };
    let (row, column): (u8, u8) = (kani::any(), kani::any());
    let (other_row, other_column): (u8, u8) = (kani::any(), kani::any());
    kani::assume(from <= 64 && to <= 64 && row < to && other_row < to && column < from && other_column < from);
    let index = u32::from(row) * u32::from(from) + u32::from(column);
    let cell = settings.cell(u32::from(row), u32::from(column));
    assert_eq!(cell, matrix.wrapping_add(index * 4));
    let other = settings.cell(u32::from(other_row), u32::from(other_column));
    assert_eq!(cell == other, (row, column) == (other_row, other_column));
}

/// 範囲: 全ての 32 ビットの配置。
#[kani::proof]
#[kani::unwind(5)]
fn x3d_low_channel() {
    let mask: u32 = kani::any();
    let mut before = 0;
    for bit in 0..3 {
        if mask & (1 << bit) != 0 {
            before += 1;
        }
    }
    assert_eq!(low_channel(mask), if mask & LOW == 0 { u32::MAX } else { before });
}
