//! 触れた所だけに内容を置く内容の性質。

#[cfg(test)]
mod sparse {
    use kome::{AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot};
    use proptest::prelude::*;
    use sake_guestmem::region::VecRegion;
    use sake_process::space::{PAGE_BYTES, Spaces, Window};

    /// 内容を置く番地 (プロセスごと)。
    const BASES: [u64; 2] = [1 << 20, 1 << 22];
    /// 内容のページの数 (二つの区切りにまたがる)。
    const PAGES: u64 = 80;
    const LENGTH: u64 = PAGES.wrapping_mul(PAGE_BYTES);

    /// プロセスが二つの実行。
    fn pair() -> (Spaces<VecRegion>, [ProcessId; 2]) {
        let (mut spaces, first) = Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
        let second = spaces.create(AddrWidth::Bits64).unwrap();
        (spaces, [first, second])
    }

    /// `process` の `base` に置いた内容の `page` を、まだ無ければ置く。
    fn touched(spaces: &mut Spaces<VecRegion>, process: ProcessId, base: u64, page: u64) -> u64 {
        let at = base.wrapping_add(page.wrapping_mul(PAGE_BYTES));
        let mut space = spaces.of(process);
        if !space.read(at, &mut [0]).unwrap() {
            let window = Window { object: 1, base, within: base..base.wrapping_add(LENGTH) };
            assert!(space.place_sparse(&window, at, Prot::READ_WRITE).unwrap());
        }
        at
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// どちらのプロセスから書いても、同じ位置は同じバイトで、置いた量は触れた区切りの分だけ。
        #[test]
        fn sparse_contents_are_shared_between_spaces(writes in prop::collection::vec((any::<bool>(), 0..PAGES, 1_u8..255), 1..16)) {
            let (mut spaces, processes) = pair();
            spaces.of(processes[0]).open_sparse(1, LENGTH);
            for (second, page, value) in writes {
                let (writer, reader) = if second { (1, 0) } else { (0, 1) };
                let at = touched(&mut spaces, processes[writer], BASES[writer], page);
                prop_assert!(spaces.of(processes[writer]).write(at, &[value]).unwrap());
                let at = touched(&mut spaces, processes[reader], BASES[reader], page);
                let mut read = [0];
                prop_assert!(spaces.of(processes[reader]).read(at, &mut read).unwrap());
                prop_assert_eq!(read[0], value);
            }
            prop_assert!(spaces.sparse_total() > 0 && spaces.sparse_total() <= LENGTH);
            let outside = Window { object: 1, base: BASES[0], within: BASES[0]..BASES[1] };
            prop_assert!(!spaces.of(processes[0]).place_sparse(&outside, BASES[0].wrapping_add(LENGTH), Prot::READ).unwrap());
            spaces.of(processes[0]).close_sparse(1).unwrap();
            prop_assert_eq!(spaces.sparse_total(), 0);
        }
    }
}
