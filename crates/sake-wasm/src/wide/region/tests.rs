use super::*;
use sake_harness::wide::Guest;
use sake_meter::Off;
use crate::{compiler::Passes, wide::dispatch::Arch};

/// 欄ごとの直接の走査と同じ答えを、空の領域・複数のブロック・無作為な命令列でも得る。
#[test]
fn shared_slots_match_the_direct_state_scan() {
    fn check<M: Arch>(blocks: &[Block<M>]) {
        let changed: Vec<_> = M::Input::all().filter(|input| blocks.iter().any(|block| block.steps.iter().any(|step| super::super::changes(block, step).iter().any(|(other, _)| M::slot(*other) == M::slot(*input))))).collect();
        let flags = blocks.iter().any(|block| block.steps.iter().any(|step| flags_write(block, step) != FlagsWrite::Unchanged));
        let actual = Shared::of(blocks);
        assert_eq!(actual.changed, changed);
        assert_eq!(actual.flags, flags);
    }
    fn cases<M: Arch>() where M::Cpu: Guest {
        check::<M>(&[]);
        for seed in 0..64u64 {
            let blocks: Vec<_> = (0..3u64).map(|part| {
                let raw = super::super::state_cases::lifted::<M>(seed.saturating_mul(3).saturating_add(part));
                crate::tier::optimize(raw, Passes::default(), &mut Off).block
            }).collect();
            check(&blocks);
        }
    }
    cases::<sake_ssa::x64::X64>();
    cases::<sake_ssa::arm64::Arm64>();
}
