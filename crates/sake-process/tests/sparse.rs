//! 触れた所だけに内容を置く内容の性質。

#[cfg(test)]
mod sparse {
    use kome::{AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot};
    use proptest::prelude::*;
    use sake_guestmem::region::VecRegion;
    use sake_process::space::{Object, PAGE_BYTES, Spaces, Window};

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
            let window = Window { object: Object::Segment(1), base, within: base..base.wrapping_add(LENGTH) };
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
            spaces.of(processes[0]).open_sparse(Object::Segment(1), LENGTH);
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
            let outside = Window { object: Object::Segment(1), base: BASES[0], within: BASES[0]..BASES[1] };
            prop_assert!(!spaces.of(processes[0]).place_sparse(&outside, BASES[0].wrapping_add(LENGTH), Prot::READ).unwrap());
            spaces.of(processes[0]).close_sparse(Object::Segment(1)).unwrap();
            prop_assert_eq!(spaces.sparse_total(), 0);
        }

        /// 番地を通さない読み書きは、番地を通した読み書きと同じ内容を見る。
        #[test]
        fn sparse_contents_are_read_and_written_without_addresses(at in 0..LENGTH - 9000, data in prop::collection::vec(any::<u8>(), 1..9000), page in 0..PAGES) {
            let (mut spaces, processes) = pair();
            let object = Object::Queue { number: 3, part: 1 };
            spaces.of(processes[0]).open_sparse(object, LENGTH);
            let mut before = vec![1; data.len()];
            spaces.of(processes[0]).read_sparse(object, at, &mut before).unwrap();
            prop_assert_eq!(before, vec![0; data.len()]);
            spaces.of(processes[0]).write_sparse(object, at, &data).unwrap();
            let mut after = vec![0; data.len()];
            spaces.of(processes[1]).read_sparse(object, at, &mut after).unwrap();
            prop_assert_eq!(&after, &data);
            // 番地を通して読んでも同じ。
            let spot = BASES[0].wrapping_add(page.wrapping_mul(PAGE_BYTES));
            let window = Window { object, base: BASES[0], within: BASES[0]..BASES[0].wrapping_add(LENGTH) };
            prop_assert!(spaces.of(processes[0]).place_sparse(&window, spot, Prot::READ_WRITE).unwrap());
            let offset = page.wrapping_mul(PAGE_BYTES);
            let (mut mapped, mut direct) = (vec![0; 16], vec![0; 16]);
            prop_assert!(spaces.of(processes[0]).read(spot, &mut mapped).unwrap());
            spaces.of(processes[0]).read_sparse(object, offset, &mut direct).unwrap();
            prop_assert_eq!(mapped, direct);
            let mut outside = [7; 4];
            prop_assert!(spaces.of(processes[0]).read_sparse(object, LENGTH - 3, &mut outside).is_err());
            prop_assert!(spaces.of(processes[0]).write_sparse(object, LENGTH - 3, &outside).is_err());
            prop_assert_eq!(outside, [7; 4]);
            prop_assert_eq!(spaces.segment_total(), 0);
            spaces.discard_sparse(object).unwrap();
            prop_assert_eq!(spaces.sparse_total(), 0);
        }
    }
}
