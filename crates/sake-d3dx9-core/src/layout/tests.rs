//! 並びの重なり方の性質。要素の番地を一つずつ見る数え方と比べる。

use proptest::prelude::*;
use sake_mem::guest::{Extent, Va, overlaps};

use super::{Arrays, laid_apart};
use crate::samples::config;

/// 入力は二語、答えは四語。
const IN: usize = 8;
const OUT: usize = 16;

fn element(start: u32, step: u32, index: u32) -> u32 {
    start.saturating_add(step.saturating_mul(index))
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn accepted_layouts_never_mix_elements(
        out in 1000u32..1100, input in 1000u32..1100, out_step in 0u32..48, other in prop::option::weighted(0.3, 0u32..48), count in 0u32..6,
    ) {
        // 同じ幅の構造体の別の場所に在る並びは幅が同じときだけ受け付けるので、多くは同じ幅にする。
        let in_step = other.unwrap_or(out_step);
        let accepted = laid_apart::<2, 4>(Arrays { out: Va::new(out), out_step, input: Va::new(input), in_step }, count);
        let outputs_clash = (0..count).any(|a| (0..a).any(|b| overlaps(Extent { at: element(out, out_step, a), len: OUT }, Extent { at: element(out, out_step, b), len: OUT })));
        let input_clashes = (0..count).any(|a| (0..count).any(|b| overlaps(Extent { at: element(out, out_step, a), len: OUT }, Extent { at: element(input, in_step, b), len: IN })));
        if accepted {
            prop_assert!(!outputs_clash);
            prop_assert!(out == input || !input_clashes);
        }
        // 全体が離れた並びは、答えの要素どうしが離れていれば受け付ける。
        let span = |start, step, len: usize| (start, usize::try_from(element(0, step, count.saturating_sub(1))).unwrap_or(0).saturating_add(len));
        let ((a, a_len), (b, b_len)) = (span(out, out_step, OUT), span(input, in_step, IN));
        if count != 0 && !overlaps(Extent { at: a, len: a_len }, Extent { at: b, len: b_len }) && !outputs_clash {
            prop_assert!(accepted);
        }
    }
}
