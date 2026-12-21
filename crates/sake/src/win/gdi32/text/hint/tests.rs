//! 字形の命令の機械を、小さな命令の列で確かめる。em は 64 単位・64 画素なので、em の 1 単位が 1 画素 (64) になる。

use super::{Programs, after, fitted, skipped};
use crate::win::gdi32::text::ttf::OutlinePoint;

/// 横の座標 (縦は 0) の点の輪郭。
fn contour(xs: &[i16]) -> Vec<OutlinePoint> {
    xs.iter().map(|&x| OutlinePoint { x, y: 0, on: true }).collect()
}

/// `font` を fpgm、`code` を字形の命令にして動かした、横の座標。
fn moved(font: &[u8], prep: &[u8], code: &[u8], contours: &[&[i16]]) -> Option<Vec<i64>> {
    let contours: Vec<_> = contours.iter().map(|xs| contour(xs)).collect();
    let programs = Programs { font, prep, control: &[0, 3, 0, 5] };
    Some(fitted(&programs, code, &contours, 64, 64)?.into_iter().flatten().map(|point| point.x).collect())
}

#[test]
fn the_pushes_are_skipped_whole() {
    let pushes: [(&[u8], Option<usize>); 7] = [
        (&[0x40, 3, 1, 2, 3, 0x20], Some(5)),
        (&[0x41, 2, 0, 1, 0, 2], Some(6)),
        (&[0xB0, 9], Some(2)),
        (&[0xB7], Some(9)),
        (&[0xB8, 0, 9], Some(3)),
        (&[0xBF], Some(17)),
        (&[0x40], None),
    ];
    for (code, next) in pushes {
        assert_eq!(after(code, 0), next, "{code:x?}");
    }
}

#[test]
fn the_branches_nest() {
    // IF { IF ELSE EIF } ELSE [0x59 を押す] EIF の、外の IF の後から。
    let code = [0x58, 0x1B, 0x59, 0x1B, 0xB0, 0x59, 0x59, 0x20];
    assert_eq!(skipped(&code, 0, true), Some(4));
    assert_eq!(skipped(&code, 0, false), Some(7));
    assert_eq!(skipped(&code[..6], 4, false), None);
}

#[test]
fn the_relative_moves_keep_the_outline_distance() {
    // SCFS(点 0, 70)、SRP0(0)、MDRP(点 1): 点 1 は点 0 から 10 画素のまま。
    assert_eq!(moved(&[], &[], &[0xB1, 0, 70, 0x48, 0xB1, 1, 0, 0x10, 0xC0], &[&[2, 12, 20]]), Some(vec![70, 710, 1280]));
}

#[test]
fn the_interpolation_keeps_the_ratio() {
    // SHPIX(点 2, 64)、SRP1(0)、SRP2(2)、IP(点 1): 0・5・20 の 20 が 21 になれば 5 は 5.25。
    assert_eq!(moved(&[], &[], &[0xB1, 2, 64, 0x38, 0xB2, 1, 2, 0, 0x11, 0x12, 0x39], &[&[0, 5, 20]]), Some(vec![0, 336, 1344]));
    // 重なる参照点は断る。
    assert_eq!(moved(&[], &[], &[0xB2, 1, 0, 0, 0x11, 0x12, 0x39], &[&[0, 5, 20]]), None);
}

#[test]
fn a_contour_follows_its_reference() {
    // 点 2 (輪郭 1 の初め) を 32 動かし、SZPS(1)・SRP1(2)・SHC(輪郭 1)。
    assert_eq!(moved(&[], &[], &[0xB1, 2, 32, 0x38, 0xB2, 1, 2, 1, 0x16, 0x11, 0x35], &[&[0, 1], &[2, 3, 4]]), Some(vec![0, 64, 160, 224, 288]));
    assert_eq!(moved(&[], &[], &[0xB0, 0, 0x16], &[&[0]]), None);
}

#[test]
fn the_calls_repeat_the_body() {
    // 関数 5: 点 0 を、制御値 1 (5 画素) だけ動かす。LOOPCALL で 3 回、CALL で 1 回。
    let font = [0xB0, 5, 0x2C, 0xB1, 0, 1, 0x45, 0x38, 0x2D];
    assert_eq!(moved(&font, &[], &[0xB1, 3, 5, 0x2A, 0xB0, 5, 0x2B], &[&[0]]), Some(vec![20 * 64]));
    // 自分を呼び続ける関数と、無い関数は断る。
    assert_eq!(moved(&[0xB0, 5, 0x2C, 0xB0, 5, 0x2B, 0x2D], &[], &[0xB0, 5, 0x2B], &[&[0]]), None);
    assert_eq!(moved(&[], &[], &[0xB0, 5, 0x2B], &[&[0]]), None);
}

#[test]
fn the_prep_program_can_stop_the_glyph_programs() {
    // INSTCTRL(値 1, 選択 1) の後は、字形の命令を動かさない。
    let shift = [0xB1, 0, 64, 0x38];
    assert_eq!(moved(&[], &[], &shift, &[&[1]]), Some(vec![128]));
    assert_eq!(moved(&[], &[0xB1, 1, 1, 0x8E], &shift, &[&[1]]), Some(vec![64]));
    assert_eq!(moved(&[], &[0xB1, 1, 2, 0x8E], &shift, &[&[1]]), None);
}

#[test]
fn the_unknown_programs_are_refused() {
    // 空の積み重ね、知らない命令 (IUP)、無い点。
    let refused: [&[u8]; 3] = [&[0x21], &[0x30], &[0xB1, 9, 64, 0x38]];
    for code in refused {
        assert_eq!(moved(&[], &[], code, &[&[0]]), None, "{code:x?}");
    }
}

#[test]
fn the_endless_programs_are_refused() {
    // 関数 0 は関数 1 (空) を 32767 回呼ぶ。一度なら動き、32767 回なら命令の数の上限で断る。
    let font = [0xB0, 0, 0x2C, 0xB9, 0x7F, 0xFF, 0, 1, 0x2A, 0x2D, 0xB0, 1, 0x2C, 0x2D];
    assert_eq!(moved(&font, &[], &[0xB0, 0, 0x2B], &[&[0]]), Some(vec![0]));
    assert_eq!(moved(&font, &[], &[0xB9, 0x7F, 0xFF, 0, 0, 0x2A], &[&[0]]), None);
}
