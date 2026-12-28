//! Shared generated lifted blocks for wide state planning tests.
use sake_cpu::exec::BlockLimit;
use sake_harness::wide::{CODE, Guest, case};
use sake_isa::Addr64;
use sake_ssa::{Rounding, ir::Block, lift::Reach};
use super::dispatch::Arch;

pub(super) fn lifted<M: Arch>(seed: u64) -> Block<M> where M::Cpu: Guest {
    let input = case::<M::Cpu>(seed, 8, |ram, pc| {
        match M::reach(M::decode(ram, Addr64::new(pc)).ok()?) {
            Reach::Inside => Some(false),
            Reach::Last => Some(true),
            Reach::Before(_) => None,
        }
    });
    M::lift(&mut input.ram.clone(), Addr64::new(CODE), None, BlockLimit::MAX, Rounding::Exact)
}
