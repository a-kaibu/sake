//! Immutable changed-state rows of a straight block. Each row is relative to the block entrance, not the preceding state.
use sake_ssa::ir::{Block, Node, Step, Value};
use super::Target;

pub(super) struct Changes<M: Target> {
    pairs: Vec<(M::Input, Value)>,
    ends: Vec<usize>,
}

impl<M: Target> Changes<M> {
    /// Preserve the exact order of the portable typed state fields. All steps remain complete in the IR.
    pub(super) fn new(block: &Block<M>) -> Self {
        let mut pairs = Vec::new();
        let mut ends = Vec::with_capacity(block.steps.len().saturating_add(1));
        ends.push(0);
        for step in &block.steps {
            for (input, value) in M::outs(step.after()) {
                if block.node(value) != Some(Node::Input(input)) {
                    pairs.push((input, value));
                }
            }
            ends.push(pairs.len());
        }
        Self { pairs, ends }
    }

    /// Row after exactly completed instructions in this block. No row for the entrance.
    pub(super) fn after(&self, completed: u32) -> Option<&[(M::Input, Value)]> {
        let end = usize::try_from(completed).ok()?;
        let start = end.checked_sub(1)?;
        self.pairs.get(*self.ends.get(start)?..*self.ends.get(end)?)
    }
}

/// The count was checked against the block length; the inclusive endpoint does not overflow at u32::MAX.
pub(super) const fn completed(count: u32) -> core::ops::RangeInclusive<u32> {
    1..=count
}

pub(super) fn row<'a, M: Target>(block: &Block<M>, cached: Option<&'a Changes<M>>, step: &Step<M>, completed: u32) -> std::borrow::Cow<'a, [(M::Input, Value)]> {
    match cached.and_then(|cache| cache.after(completed)) {
        Some(row) => std::borrow::Cow::Borrowed(row),
        None => std::borrow::Cow::Owned(super::changes(block, step)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_ssa::x64::X64;
    use sake_ssa::arm64::Arm64;
    use super::super::dispatch::Arch;
    use sake_harness::wide::Guest;
    use sake_ssa::isa::Statepoint;

    fn check<M: Arch>() where M::Cpu: Guest {
        for seed in 0..128u64 {
            let raw = super::super::state_cases::lifted::<M>(seed);
            let simple=sake_ssa::simplify::simplify_owned(raw);
            let table=Changes::new(&simple);
            assert!(table.after(0).is_none());
            for (n,step) in completed(u32::try_from(simple.steps.len()).unwrap()).zip(&simple.steps){
                assert_eq!(table.after(n).unwrap(), super::super::changes(&simple,step));
                assert_eq!(row(&simple,Some(&table),step,n).as_ref(), super::super::changes(&simple,step));
                assert_eq!(super::super::cached_uses(&simple,step,Some(&table),n),super::super::cached_uses(&simple,step,None,n));
            }
            assert!(table.after(u32::try_from(simple.steps.len()).unwrap().saturating_add(1)).is_none());
            // Invalid statepoint must be rejected before the cache is populated.
            let mut invalid = simple.clone();
            if let Some(first) = invalid.steps.first_mut() {
                first.after = first.after.map(|_| Value(u32::MAX));
            }
            let mut cache = None;
            assert!(super::super::Sketch::new(&invalid,None,false,Some(&mut cache)).is_none());
            assert!(cache.is_none());
        }
    }

    #[test]
    fn completed_steps_terminate_at_the_checked_maximum() {
        assert_eq!(completed(0).next(), None);
        assert_eq!(completed(1).collect::<Vec<_>>(), vec![1]);
        let mut end = completed(u32::MAX);
        assert_eq!(end.nth(usize::try_from(u32::MAX.saturating_sub(1)).unwrap()), Some(u32::MAX));
        assert_eq!(end.next(), None);
    }

    #[test]
    fn cached_rows_match_direct_changes() {
        check::<X64>();
        check::<Arm64>();
    }
}
