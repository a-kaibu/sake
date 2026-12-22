//! DirectDraw の色のキーの検査と、モードの列挙の旗の性質。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Ok(None),
        (1, Some(value)) => Ok(Some(value)),
        _ => Err(0x8007_0057),
    };
    assert_eq!(super::surface::fast_key(flags, key), expected);
}

/// 主面への転送が DDERR_INVALIDRECT で拒む矩形は、画素を一つも含まない矩形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_empty_rects_hold_no_pixel() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let (x, y): (i32, i32) = kani::any();
    let holds = |x: i32, y: i32| left <= x && x < right && top <= y && y < bottom;
    let empty = Rect { left, top, right, bottom }.is_empty();
    assert!(!(empty && holds(x, y)));
    assert!(empty || holds(left, top));
}

/// 渡した後の数は渡す前より必ず一つ多い (0 へ回らない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_one_reference() {
    let refs: u32 = kani::any();
    match super::api::lent(refs) {
        Some(after) => assert_eq!(u64::from(after), u64::from(refs) + 1),
        None => assert_eq!(refs, u32::MAX),
    }
}

/// 出力先へ書くのは、集約でなく出力先が NULL でないときだけ。受けるのは旗も集約も無く出力先があるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_clipper_refusals() {
    let (flags, out, outer): (u32, u32, u32) = kani::any();
    let expected = if outer != 0 {
        Some(ClipperRefusal::Untouched(0x8004_0110))
    } else if out == 0 {
        Some(ClipperRefusal::Untouched(0x8007_0057))
    } else if flags != 0 {
        Some(ClipperRefusal::Cleared(0x8007_0057))
    } else {
        None
    };
    assert_eq!(super::api::clipper_refusal(flags, out, outer), expected);
}

/// 32 ビットの全ての座標の組で、隔たりは 64 ビットの差と同じ (あふれない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_distances_cover_every_coordinate() {
    let (from, to): (i32, i32) = kani::any();
    assert_eq!(super::blit::distance(from, to), u32::try_from(i64::from(to) - i64::from(from)).ok());
}

/// EnumDisplayModes の旗: 任意の旗で、測った 0 から 3 だけを受け、レートを渡すかは DDEDM_REFRESHRATES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_flags() {
    use super::query::Refresh;
    let flags: u32 = kani::any();
    match Refresh::of_flags(flags) {
        Some(Refresh::Each) => assert!(flags < 4 && flags & 1 == 1),
        Some(Refresh::Unasked) => assert!(flags < 4 && flags & 1 == 0),
        None => assert!(flags >= 4),
    }
}

/// モードの記述の語: 任意の縦横と周波数で、縦横・行のバイト数・周波数・深さが実機の位置にあり、どの語も短い形 (0x6c) に収まり、
/// 二つの形の違いは大きさの語だけ。
#[kani::proof]
#[kani::unwind(13)]
fn ddraw_mode_words() {
    use super::query::{DescForm, mode_words};
    let (width, height, rate): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let second = mode_words((width, height, 32), rate, DescForm::Second);
    let first = mode_words((width, height, 32), rate, DescForm::First);
    assert_eq!((second[0], first[0]), ((0, 0x7c), (0, 0x6c)));
    assert_eq!((second[2], second[3], second[4], second[5]), ((8, height), (12, width), (16, width.wrapping_mul(4)), (24, rate)));
    assert_eq!(second[8], (0x54, 32));
    for index in 1..second.len() {
        assert_eq!(second[index], first[index]);
        assert!(second[index - 1].0 + 4 <= second[index].0 && second[index].0 + 4 <= 0x6c);
    }
}

use super::api::ClipperRefusal;
use super::blit::Rect;
