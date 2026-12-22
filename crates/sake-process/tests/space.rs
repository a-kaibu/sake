//! アドレス空間と実行の一回分を、ページごとの表 (一ページずつ書き換えるだけのもの) と比べる。

#[cfg(test)]
mod space {
    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits, MemFaultKind, Prot, Resource};
    use proptest::prelude::*;
    use sake::end::Broken;
    use sake::host::Control;
    use sake_guestmem::region::VecRegion;
    use sake_isa::{Addr64, Bus as _};
    use sake_process::abort::{Abort, remaining};
    use sake_process::space::{PAGE_BYTES, Ran, Space, Why, is_accessible, page_down, page_up, within_page};

    const PAGES: usize = 16;

    /// 一ページの権限と、先頭のバイト (残りは 0)。塞いだ所は内容が無い。
    type Model = [Option<(Prot, Option<u8>)>; PAGES];

    #[derive(Clone, Debug)]
    enum Step {
        Place(Prot, Option<u8>),
        Bar,
        Unmap,
        Protect(Prot),
        Populate(usize, Prot),
        Write(u8),
    }

    fn space(limits: Limits, width: AddrWidth) -> Space<VecRegion> {
        Space::new(Kernel::new(InstanceId::new(1), limits).unwrap().0, width, VecRegion::default()).unwrap()
    }

    fn count(page: usize) -> u64 {
        u64::try_from(page).unwrap()
    }

    fn steps() -> impl Strategy<Value = Vec<(usize, usize, Step)>> {
        let prot = || prop::sample::select(vec![Prot::NONE, Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE]);
        let step = prop_oneof![
            (prot(), any::<Option<u8>>()).prop_map(|(prot, first)| Step::Place(prot, first)),
            Just(Step::Bar),
            Just(Step::Unmap),
            prot().prop_map(Step::Protect),
            (0..PAGES, prot()).prop_map(|(at, prot)| Step::Populate(at, prot)),
            any::<u8>().prop_map(Step::Write),
        ];
        proptest::collection::vec((0..PAGES, 1..=6usize, step).prop_map(|(start, len, step)| (start, start.checked_add(len).unwrap().min(PAGES), step)), 1..24)
    }

    proptest! {
        /// 置く・塞ぐ・外す・権限を変える・足りない所を埋める・書くの列の後、どのページの読み書きの可否も内容も、ページごとの表と同じ。
        #[test]
        fn a_space_follows_a_page_map(steps in steps(), high in any::<bool>()) {
            // 32 ビットの番地に収まらない所でも同じ。
            let (width, base) = if high { (AddrWidth::Bits64, 0x7FF0_0000_0000) } else { (AddrWidth::Bits32, 0x1000_0000) };
            let mut space = space(Limits::DEFAULT, width);
            let at = |page: usize| count(page).wrapping_mul(PAGE_BYTES).wrapping_add(base);
            let mut model: Model = [None; PAGES];
            for (start, end, step) in steps {
                let clear = model[start..end].iter().all(Option::is_none);
                match step {
                    Step::Place(prot, first) if clear => {
                        space.place(at(start), at(end), prot, first.as_slice()).unwrap().unwrap();
                        model[start..end].fill(Some((prot, Some(0))));
                        model[start] = Some((prot, Some(first.unwrap_or(0))));
                    }
                    Step::Bar if clear => {
                        space.bar(at(start), at(end)).unwrap().unwrap();
                        model[start..end].fill(Some((Prot::NONE, None)));
                    }
                    Step::Unmap => {
                        space.unmap(at(start), at(end)).unwrap().unwrap();
                        model[start..end].fill(None);
                    }
                    // 塞いだ所には権限を与えない (内容が無い)。
                    Step::Protect(prot) if model[start..end].iter().flatten().all(|(_, held)| held.is_some()) => {
                        space.protect(at(start), at(end), prot).unwrap().unwrap();
                        model[start..end].iter_mut().flatten().for_each(|held| held.0 = prot);
                    }
                    Step::Populate(page, prot) if (start..end).contains(&page) && model[page].is_none() => {
                        space.populate(at(page), at(start), at(end), prot).unwrap();
                        let low = (start..page).rev().find(|below| model[*below].is_some()).map_or(start, |below| below.checked_add(1).unwrap());
                        let high = (page..end).find(|above| model[*above].is_some()).unwrap_or(end);
                        model[low..high].fill(Some((prot, Some(0))));
                    }
                    Step::Write(value) => {
                        // 範囲の全てが書けるときだけ、全てのページの先頭へ書く。
                        let len = usize::try_from(at(end).wrapping_sub(at(start))).unwrap();
                        let mut data = vec![0; len];
                        data.iter_mut().step_by(usize::try_from(PAGE_BYTES).unwrap()).for_each(|byte| *byte = value);
                        let writable = model[start..end].iter().all(|held| held.is_some_and(|(prot, _)| prot.allows(Access::Write)));
                        prop_assert_eq!(space.write(at(start), &data).unwrap(), writable);
                        if writable {
                            model[start..end].iter_mut().flatten().for_each(|held| held.1 = Some(value));
                        }
                    }
                    Step::Place(..) | Step::Bar | Step::Protect(_) | Step::Populate(..) => {}
                }
                for (page, held) in model.iter().enumerate() {
                    let mut bytes = [0xEE; 2];
                    let readable = held.is_some_and(|(prot, _)| prot.allows(Access::Read));
                    prop_assert_eq!(space.read(at(page), &mut bytes).unwrap(), readable);
                    prop_assert_eq!(bytes, if readable { [held.unwrap().1.unwrap(), 0] } else { [0xEE; 2] });
                }
            }
            prop_assert_eq!(space.finish(), Ok(()));
        }

        #[test]
        fn pages_round_as_the_quotient_does(at in 0..=u64::MAX - PAGE_BYTES, len in 0..20_000usize, read in any::<bool>(), write in any::<bool>(), execute in any::<bool>()) {
            prop_assert_eq!(page_down(at), at.wrapping_sub(at % PAGE_BYTES));
            prop_assert_eq!(page_up(at), at.div_ceil(PAGE_BYTES).wrapping_mul(PAGE_BYTES));
            let rest = usize::try_from(page_down(at).wrapping_add(PAGE_BYTES).wrapping_sub(at)).unwrap();
            prop_assert_eq!(within_page(at, len), rest.min(len));
            let prot = Prot::NONE.with_if(Access::Read, read).with_if(Access::Write, write).with_if(Access::Execute, execute);
            prop_assert_eq!(is_accessible(prot), read || write || execute);
        }
    }

    /// 足りない資源は答えとして返り、その後も同じ空間を使えて、終わるときに何も残らない。
    #[test]
    fn a_space_out_of_resources_still_ends_clean() {
        let mut refusals = Vec::new();
        for limits in [Limits::DEFAULT.with_mappings(1), Limits::DEFAULT.with_backings(1), Limits::DEFAULT.with_backing_bytes(PAGE_BYTES * 4)] {
            let mut space = space(limits, AddrWidth::Bits64);
            space.place(0x1_0000, 0x1_4000, Prot::READ_WRITE, b"kept").unwrap().unwrap();
            assert_eq!(space.peak_bytes(), 0x4000);
            refusals.extend([
                space.place(0x2_0000, 0x2_1000, Prot::READ, &[]).unwrap().err(),
                space.bar(0x3_0000, 0x3_1000).unwrap().err(),
                space.unmap(0x1_1000, 0x1_2000).unwrap().err(),
                space.protect(0x1_1000, 0x1_2000, Prot::READ).unwrap().err(),
                space.populate(0x4_0000, 0x4_0000, 0x4_1000, Prot::READ).err().map(|abort| match abort {
                    Abort::Limit(resource) => resource,
                    other @ (Abort::Broken(_) | Abort::StepLimit | Abort::Halted) => panic!("{other:?}"),
                }),
            ]);
            let mut kept = [0; 4];
            assert!(space.read(0x1_0000, &mut kept).unwrap());
            assert_eq!(&kept, b"kept");
            assert_eq!(space.finish(), Ok(()));
        }
        let (maps, backs, bytes) = (Some(Resource::Mappings), Some(Resource::Backings), Some(Resource::BackingBytes));
        assert_eq!(refusals, [maps, maps, maps, maps, maps, backs, None, None, None, backs, bytes, None, None, None, bytes]);
    }

    /// 空の範囲は内部の状態の誤りで、空間は変わらない。
    #[test]
    fn an_empty_range_is_refused() {
        let mut space = space(Limits::DEFAULT, AddrWidth::Bits64);
        let empty = Err(Abort::Broken(Broken::State("空の範囲")));
        assert_eq!(space.place(0x1000, 0x1000, Prot::READ, &[]), empty);
        assert_eq!(space.bar(0x2000, 0x1000), empty);
        assert_eq!(space.unmap(0x1000, 0x1000), empty);
        assert_eq!(space.finish(), Ok(()));
    }

    struct Stopping(bool);

    impl Control for Stopping {
        fn begin(&mut self) -> InstanceId {
            InstanceId::new(1)
        }

        fn halted(&mut self) -> bool {
            self.0
        }
    }

    #[test]
    fn a_run_goes_on_until_the_host_or_the_limit_stops_it() {
        for (halted, steps, limit, answer) in [
            (false, 0, 10, Ok(10)),
            (false, 9, 10, Ok(1)),
            (false, 10, 10, Err(Abort::StepLimit)),
            (false, 11, 10, Err(Abort::StepLimit)),
            (false, 0, u64::MAX, Ok(u64::MAX)),
            (true, 0, 10, Err(Abort::Halted)),
            (true, 10, 10, Err(Abort::Halted)),
        ] {
            assert_eq!(remaining(&mut Stopping(halted), steps, limit), answer);
        }
    }

    fn ran(why: Why, steps: u64) -> Result<Ran<Why>, Broken> {
        Ok(Ran { exit: why, why, steps })
    }

    /// 命令の数を使い切ったスレッドはそのまま次へ進み、他の理由で止まったスレッドは、戻すまで進まない。
    #[test]
    fn a_thread_waits_until_it_is_resumed() {
        let mut space = space(Limits::DEFAULT, AddrWidth::Bits64);
        space.place(0x1000, 0x2000, Prot::READ_WRITE, &[]).unwrap().unwrap();
        let thread = space.thread().unwrap();
        let (first, fault) = space.turn(7, |_| None, |_, budget| ran(Why::Budget, budget)).unwrap();
        assert_eq!((first, fault), (Ran { exit: Why::Budget, why: Why::Budget, steps: 7 }, None));
        // 実行の中で書いた内容は、実行の後に見える。
        let trapped = space.turn(1, |_| None, |memory, _| {
            memory.store(Addr64::new(0x1000), b"in").unwrap();
            ran(Why::Trap, 1)
        });
        assert_eq!(trapped, Ok((Ran { exit: Why::Trap, why: Why::Trap, steps: 1 }, None)));
        let mut seen = [0; 2];
        assert!(space.read(0x1000, &mut seen).unwrap());
        assert_eq!(&seen, b"in");
        let idle = Err(Abort::Broken(Broken::State("実行待ちのスレッドが無い")));
        assert_eq!(space.turn(1, |_| None, |_, _| ran(Why::Trap, 1)), idle);
        space.resume(thread).unwrap();
        assert!(matches!(space.resume(thread), Err(Abort::Broken(Broken::Kernel(_)))));
        // 触れられない番地で止まれば、その理由が付く。
        let (_, fault) = space.turn(1, |_| None, |memory, _| {
            assert!(memory.load(Addr64::new(0x9000), &mut [0]).is_err());
            ran(Why::Fault, 0)
        }).unwrap();
        assert_eq!(fault.map(|fault| (fault.addr().get(), fault.kind())), Some((0x9000, MemFaultKind::Unmapped)));
        assert_eq!(space.finish(), Ok(()));
    }

    /// 実行器の障害と、理由の無いメモリの失敗は、ゲストの結果にせず実行を止める。
    #[test]
    fn a_broken_run_stops_the_process() {
        for (broken, answer) in [(Err(Broken::Executor("誤り")), Broken::Executor("誤り")), (ran(Why::Fault, 0), Broken::State("メモリの失敗の理由が無い"))] {
            let mut space = space(Limits::DEFAULT, AddrWidth::Bits32);
            space.thread().unwrap();
            assert_eq!(space.turn(1, |_| None, |_, _| broken), Err(Abort::Broken(answer)));
        }
        let mut space = space(Limits::DEFAULT.with_threads(0), AddrWidth::Bits32);
        assert_eq!(space.thread(), Err(Abort::Limit(Resource::Threads)));
        assert_eq!(space.finish(), Ok(()));
    }
}
