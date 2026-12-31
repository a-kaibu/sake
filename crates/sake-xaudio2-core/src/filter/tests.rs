use proptest::prelude::*;

use super::Memory;
use crate::voice::tests::pcm_source;
use crate::voice::Filter;

/// フィルタの状態が残る鳴らし中の声は、標本が尽きても、状態を戻す拍までは静かでない。止めた声は状態を持ったまま静か。
#[test]
fn a_starved_voice_with_filter_state_is_not_quiet() {
    let mut voice = pcm_source(8);
    voice.source_mut().expect("source").running = true;
    assert!(voice.quiet());
    voice.memory = vec![Memory::default(); 2];
    assert!(!voice.quiet());
    voice.source_mut().expect("source").running = false;
    assert!(voice.quiet());
}

proptest! {
    /// 分けて通しても、一度に通しても、出力と状態は同じ。
    #[test]
    fn pieces_continue_the_state(kind in 0u32..6, frequency in 0.0f32..=1.0, damping in 0.5f32..1.5, samples in prop::collection::vec(-1.0f32..1.0, 0..64), at in 0usize..32) {
        let filter = Filter::new(kind, frequency, damping);
        prop_assume!(filter.is_some());
        let Some(filter) = filter else { return Ok(()) };
        let mut whole = samples.clone();
        let mut memory = Vec::new();
        filter.run(&mut memory, 2, &mut whole);
        let cut = (at.saturating_mul(2)).min(samples.len() & !1);
        let (mut head, mut tail) = (samples.clone(), Vec::new());
        tail.extend(head.split_off(cut));
        let mut split: Vec<Memory> = Vec::new();
        filter.run(&mut split, 2, &mut head);
        filter.run(&mut split, 2, &mut tail);
        head.extend(tail);
        prop_assert_eq!(head.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), whole.iter().map(|value| value.to_bits()).collect::<Vec<_>>());
        prop_assert_eq!(split, memory);
    }
}
