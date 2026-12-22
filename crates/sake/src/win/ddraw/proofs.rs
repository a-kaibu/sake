//! DirectDraw の色のキーの検査。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

use super::api::ClipperRefusal;
use super::blit::Rect;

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

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { crate::run::CodePage::Western } else { crate::run::CodePage::Japanese };
    let text = super::api::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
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
