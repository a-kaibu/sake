//! 共有メモリの見え方の範囲の性質。Windows 実機との照合は guest/wicsection.c。

use super::{GRANULARITY, window};
use sake_windowscodecs_core::refusal::Refusal;

/// 範囲は画素の全ての行を過不足なく含み、32 ビットに収まらないときだけ断る。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(kissat)]
fn wic_section_windows_hold_the_rows() {
    let (stride, height, offset): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let rows = u64::from(stride) * u64::from(height);
    let inside = offset % GRANULARITY;
    match window(stride, height, offset) {
        Ok((low, inner, len)) => {
            assert!(low % GRANULARITY == 0 && inner == inside && low + inner == offset);
            assert_eq!(u64::from(len), rows + u64::from(inner));
        }
        Err(refused) => assert!(refused == Refusal::ValueOverflow && rows + u64::from(inside) > u64::from(u32::MAX)),
    }
}
