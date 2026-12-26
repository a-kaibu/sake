//! 写したプロセスを、二つの独立した頁の模型と、分け合う内容の一つの模型と比べる。

#[cfg(test)]
mod fork {
    use kome::{AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot, Resource};
    use proptest::prelude::*;
    use sake_guestmem::region::VecRegion;
    use sake_process::abort::Abort;
    use sake_process::space::{PAGE_BYTES, Spaces};

    const BASE: u64 = 0x7000_0000;
    /// 自分だけの頁と、その後ろの分け合う頁の数。
    const PRIVATE: usize = 6;
    const SHARED: usize = 2;

    fn at(page: usize) -> u64 {
        BASE.wrapping_add(u64::try_from(page).unwrap().wrapping_mul(PAGE_BYTES))
    }

    /// 頁の権限と先頭のバイト。置いていない頁は `None`。
    type Page = Option<(bool, u8)>;

    fn alone(limits: Limits) -> (Spaces<VecRegion>, ProcessId) {
        Spaces::alone(Kernel::new(InstanceId::new(1), limits).unwrap().0, VecRegion::default(), AddrWidth::Bits32).unwrap()
    }

    fn check(spaces: &mut Spaces<VecRegion>, process: ProcessId, model: &[Page], shared: &[u8]) {
        let mut space = spaces.of(process);
        for (page, held) in model.iter().enumerate() {
            let mut byte = [0];
            assert_eq!(space.read(at(page), &mut byte).unwrap().then_some(byte[0]), held.map(|(_, value)| value), "頁 {page}");
            if let Some((writable, value)) = *held {
                assert_eq!(space.write(at(page), &[value]).unwrap(), writable, "頁 {page}");
            }
        }
        for (page, value) in (PRIVATE..).zip(shared) {
            let mut byte = [0];
            assert!(space.read(at(page), &mut byte).unwrap());
            assert_eq!(byte[0], *value, "分け合う頁 {page}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// 親の頁 (置いていない・読むだけ・書ける、途中で権限を替えたもの) は子に同じだけあり、写した後の書き込みは分け合う頁でだけ互いに見える。
        /// どちらが先に終わっても、残った方の内容は変わらない。
        #[test]
        fn a_forked_space_follows_two_models(
            pages in proptest::collection::vec(any::<Page>(), PRIVATE),
            split in 0..PRIVATE,
            writes in proptest::collection::vec((any::<bool>(), 0..PRIVATE.wrapping_add(SHARED), any::<u8>()), 0..24),
            parent_ends_first in any::<bool>(),
        ) {
            let (mut spaces, parent) = alone(Limits::DEFAULT);
            let mut space = spaces.of(parent);
            // 続きの二頁を一度に置いてから片方の権限を替えて、一つの内容を途中から見せる範囲も作る。
            space.place(&(at(split)..at(split.wrapping_add(1))), Prot::READ_WRITE, &[]).unwrap().unwrap();
            space.unmap(&(at(split)..at(split.wrapping_add(1)))).unwrap().unwrap();
            for (page, held) in pages.iter().enumerate() {
                if let Some((writable, value)) = *held {
                    space.place(&(at(page)..at(page.wrapping_add(1))), if writable { Prot::READ_WRITE } else { Prot::READ }, &[value]).unwrap().unwrap();
                }
            }
            space.place(&(at(PRIVATE)..at(PRIVATE.wrapping_add(SHARED))), Prot::READ_WRITE, &[]).unwrap().unwrap();
            let child = spaces.fork(parent, AddrWidth::Bits32, |start| start >= at(PRIVATE)).unwrap();
            let processes = [parent, child];
            let mut models = [pages.clone(), pages];
            let mut shared = [0; SHARED];
            for (in_child, page, value) in writes {
                let who = usize::from(in_child);
                let wrote = spaces.of(processes[who]).write(at(page), &[value]).unwrap();
                if page < PRIVATE {
                    let writable = models[who][page].is_some_and(|(writable, _)| writable);
                    prop_assert_eq!(wrote, writable);
                    if writable {
                        models[who][page] = Some((true, value));
                    }
                } else {
                    prop_assert!(wrote);
                    shared[page.wrapping_sub(PRIVATE)] = value;
                }
            }
            check(&mut spaces, parent, &models[0], &shared);
            check(&mut spaces, child, &models[1], &shared);
            let (first, last) = if parent_ends_first { (0, 1) } else { (1, 0) };
            prop_assert_eq!(spaces.of(processes[first]).finish(), Ok(()));
            check(&mut spaces, processes[last], &models[last], &shared);
            prop_assert_eq!(spaces.of(processes[last]).finish(), Ok(()));
        }
    }

    /// 写すための資源が尽きれば、止まる。
    #[test]
    fn a_fork_out_of_resources_stops() {
        for (limits, resource) in [(Limits::DEFAULT.with_backings(1), Resource::Backings), (Limits::DEFAULT.with_backing_bytes(PAGE_BYTES), Resource::BackingBytes), (Limits::DEFAULT.with_processes(1), Resource::Processes)] {
            let (mut spaces, parent) = alone(limits);
            spaces.of(parent).place(&(at(0)..at(1)), Prot::READ_WRITE, b"kept").unwrap().unwrap();
            assert_eq!(spaces.fork(parent, AddrWidth::Bits32, |_| false), Err(Abort::Limit(resource)));
            let mut kept = [0; 4];
            assert!(spaces.of(parent).read(at(0), &mut kept).unwrap());
            assert_eq!(&kept, b"kept");
        }
    }
}
