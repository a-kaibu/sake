//! 模様のブラシを作る関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;

const INFO: u32 = 0x1000;

/// 足した模様を並べる表。
#[derive(Default)]
struct Made {
    bitmap: Option<Bitmap>,
    tiles: Vec<Tile>,
}

impl Brushes for Made {
    fn bitmap(&self, _: Hgdi) -> Option<&Bitmap> {
        self.bitmap.as_ref()
    }

    fn add_tile(&mut self, tile: Tile) -> Option<Hgdi> {
        self.tiles.push(tile);
        Some(Hgdi(100))
    }
}

/// 幅 `width`、高さ 1 の 32 ビットの詰めた DIB を置いたメモリ。
fn packed(width: u32, pixels: &[u32]) -> BTreeMap<u32, u8> {
    let header = [40, width, 1, 0x0020_0001, 0, 0, 0, 0, 0, 0];
    (INFO..).zip(header.iter().chain(pixels).flat_map(|word| word.to_le_bytes())).collect()
}

fn lent<'a>(table: &'a mut Made, memory: &'a mut BTreeMap<u32, u8>) -> Brushing<'a> {
    Brushing { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

proptest! {
    #[test]
    fn a_packed_dib_becomes_its_own_pixels(pixels in prop::collection::vec(any::<u32>(), 1..8)) {
        let mut made = Made::default();
        let width = u32::try_from(pixels.len()).expect("短い行");
        let mut memory = packed(width, &pixels);
        let got = packed_brush(lent(&mut made, &mut memory), (Va::new(INFO), Number(0))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(100));
        let tile = made.tiles.first().expect("足した模様");
        prop_assert_eq!((tile.width, tile.height, tile.style), (width, 1, BS_DIBPATTERN));
        prop_assert!(matches!(&tile.cells, Cells::Color(painting) if painting.words == pixels));
    }

    #[test]
    fn null_and_unknown_usage_make_nothing(usage in 0_u32..10) {
        let mut made = Made::default();
        let mut memory = packed(1, &[0]);
        let at = if usage < UNKNOWN_USAGE { Va::new(0) } else { Va::new(INFO) };
        let got = packed_brush(lent(&mut made, &mut memory), (at, Number(usage))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(0));
        prop_assert!(made.tiles.is_empty());
    }

    #[test]
    fn a_handle_that_is_no_bitmap_makes_nothing(handle in any::<u32>()) {
        let mut made = Made::default();
        let mut memory = BTreeMap::new();
        let got = create_pattern_brush(lent(&mut made, &mut memory), (Hbitmap(handle),)).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(0));
    }

    #[test]
    fn the_default_bitmap_is_one_black_cell(handle in any::<u32>()) {
        let mut made = Made { bitmap: Some(Bitmap::Default), tiles: Vec::new() };
        let mut memory = BTreeMap::new();
        let got = create_pattern_brush(lent(&mut made, &mut memory), (Hbitmap(handle),)).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(100));
        let one = matches!(made.tiles.first(), Some(Tile { width: 1, height: 1, cells: Cells::Mono(cells), .. }) if cells.len() == 1);
        prop_assert!(one);
    }

    #[test]
    fn colors_keep_their_order(bytes in any::<[u8; 8]>()) {
        let colors = quads(&bytes);
        prop_assert_eq!(colors.iter().flat_map(|quad| quad.bytes()).collect::<Vec<_>>(), bytes.to_vec());
    }
}
