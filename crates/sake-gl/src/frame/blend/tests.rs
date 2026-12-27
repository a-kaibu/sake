//! 決まった入力と性質で確かめる。

use crate::frame::blend::Words;
use super::{Pair, blended, blended_small, dither, logic, passes, rounded};
use crate::frame::pen::Figure;
use crate::names::{Compare, DestFactor, LogicOp, SourceFactor};

/// 0 から 255 の値の色。
fn color(channels: [u8; 4]) -> [f32; 4] {
    channels.map(|channel| f32::from(channel) / 255.0)
}

#[test]
fn eight_bit_blends_match_windows() {
    let pair = Pair { source: color([200, 1, 0, 128]), held: [100, 255, 7], held_alpha: None };
    // 整数の道: ((s - 1) * (a - 1) >> 8) + (d * (256 - a) >> 8)。
    assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha), pair, Figure::Area), [98 + 50, 127, 3, 0]);
    assert_eq!(blended((SourceFactor::One, DestFactor::One), pair, Figure::Area), [255, 255, 7, 0]);
    assert_eq!(blended((SourceFactor::DstAlpha, DestFactor::OneMinusDstAlpha), pair, Figure::Area), [200, 1, 0, 0]);
    // 線の整数の道は色から引かず、点は丸めない色から計算する。
    let seen = Pair { source: [1.0, 0.2, 0.4, 1.0], held: [64, 140, 191], held_alpha: None };
    let over = (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha);
    assert_eq!(blended(over, seen, Figure::Area), [252, 49, 100, 0]);
    assert_eq!(blended(over, seen, Figure::Line), [253, 50, 101, 0]);
    assert_eq!(blended(over, seen, Figure::Point), [255, 51, 102, 0]);
    // アルファ 0 の描く色は、面の色から 1 を引く。
    assert_eq!(blended(over, Pair { source: [0.5, 0.3, 0.7, 0.0], ..seen }, Figure::Area), [63, 139, 190, 0]);
    let added = Pair { source: [0.5, 0.3, 0.7, 0.25], ..seen };
    assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::One), added, Figure::Line), [94, 158, 234, 0]);
    assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::One), added, Figure::Area), [95, 159, 235, 0]);
    let with = Pair { held_alpha: Some(64), ..pair };
    assert_eq!(blended((SourceFactor::SrcAlphaSaturate, DestFactor::Zero), with, Figure::Area)[3], 128);
    assert_eq!([0.5, -1.0, 2.0].map(rounded), [128, 0, 255]);
}

#[test]
fn small_blends_match_windows() {
    let pair = Pair { source: color([255, 128, 0, 255]), held: [0, 31, 16], held_alpha: None };
    assert_eq!(blended_small((SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha), pair, [5; 3], 0.5), [31, 16, 0, 0]);
    assert_eq!(blended_small((SourceFactor::Zero, DestFactor::One), pair, [5; 3], 0.5), [0, 31, 16, 0]);
}

#[test]
fn logic_operations_follow_the_table() {
    // 語の下の 4 ビットは、(描く値, 面の値) が (0,0)・(0,1)・(1,0)・(1,1) のときの結果を並べたもの。
    for operation in LogicOp::ALL {
        let bits = [(1, 1), (1, 0), (0, 1), (0, 0)].map(|(source, held)| logic(*operation, Words { source, held }) & 1);
        let word = bits.iter().enumerate().fold(0, |word, (place, bit)| word | bit << place);
        assert_eq!(word, operation.word() & 15, "{operation:?}");
    }
}

#[test]
fn comparisons_follow_the_table() {
    // 語の下の 3 ビットは、小さい・等しい・大きいのどれを通すか。
    for compare in Compare::ALL {
        let word = u32::from(passes(*compare, 1, 2)) | u32::from(passes(*compare, 2, 2)) << 1 | u32::from(passes(*compare, 3, 2)) << 2;
        assert_eq!(word, compare.word() & 7, "{compare:?}");
    }
}

#[test]
fn dithers_repeat_every_four_pixels() {
    assert_eq!([dither(0, 3), dither(1, 3), dither(3, 2), dither(4, 0), dither(2, 1)], [15.5, 7.5, 9.5, 0.5, 14.5].map(|value| value / 16.0));
}

#[test]
fn factors_follow_the_table() {
    let both = |source, dest| super::factors((source, dest), [0.25, 0.5], [0.125, 0.75]);
    assert_eq!(both(SourceFactor::Zero, DestFactor::One), [0.0, 1.0]);
    assert_eq!(both(SourceFactor::DstColor, DestFactor::OneMinusSrcColor), [0.125, 0.75]);
    assert_eq!(both(SourceFactor::SrcAlphaSaturate, DestFactor::OneMinusDstAlpha), [0.25, 0.25]);
}
