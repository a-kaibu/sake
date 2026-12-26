use proptest::prelude::*;

use super::{Coverage, Stage};

fn stage() -> impl Strategy<Value = Stage> {
    prop_oneof![Just(Stage::Baseline), Just(Stage::Optimized)]
}

proptest! {
    /// 番地の段は、その番地を参照実行器が実行したか、その番地を含むブロックを呼んだ段だけ (番地は 32 ビットで回る)。
    #[test]
    fn an_address_has_the_stages_that_ran_it(
        base in prop_oneof![Just(0u32), Just(u32::MAX - 8), any::<u32>()],
        interpreted in prop::collection::vec(0u32..24, 0..6),
        called in prop::collection::vec((0u32..24, stage(), 1u32..12), 0..6),
    ) {
        let mut coverage = Coverage::default();
        for at in &interpreted {
            coverage.interpret(base.wrapping_add(*at));
        }
        for &(at, stage, bytes) in &called {
            coverage.called.insert((base.wrapping_add(at), stage), bytes);
        }
        for pc in 0u32..40 {
            let stages = coverage.stages(base.wrapping_add(pc));
            prop_assert_eq!(stages.contains(&Stage::Reference), interpreted.contains(&pc));
            for wanted in [Stage::Baseline, Stage::Optimized] {
                // 同じ先頭と段は最後の記録だけが残る。
                let ran = called.iter().enumerate().any(|(index, &(at, stage, bytes))| {
                    let last = !called.iter().skip(index.saturating_add(1)).any(|&(later, other, _)| (later, other) == (at, stage));
                    stage == wanted && last && (at..at.saturating_add(bytes)).contains(&pc)
                });
                prop_assert_eq!(stages.contains(&wanted), ran, "番地 {}", pc);
            }
        }
    }
}
