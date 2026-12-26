//! アドレス空間と実行の一回分を、ページごとの表 (一ページずつ書き換えるだけのもの) と比べる。

#[cfg(test)]
mod space {
    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot, Resource};
    use proptest::prelude::*;
    use sake_core::end::Broken;
    use sake_core::host::Control;
    use sake_guestmem::region::VecRegion;
    use sake_isa::{Addr64, Bus as _};
    use sake_process::abort::{Spent, Abort, remaining};
    use sake_process::space::{PAGE_BYTES, Ran, Space, Spaces, Why, is_accessible, page_down, page_up, within_page};

    const PAGES: usize = 16;

    /// 一ページの権限と、先頭のバイト (残りは 0)。
    type Model = [Option<(Prot, u8)>; PAGES];

    #[derive(Clone, Debug)]
    enum Step {
        Place(Prot, Option<u8>),
        Unmap,
        Protect(Prot),
        Populate(usize, Prot),
        Write(u8),
    }

    /// プロセスが一つの実行。
    fn alone(limits: Limits, width: AddrWidth) -> (Spaces<VecRegion>, ProcessId) {
        Spaces::alone(Kernel::new(InstanceId::new(1), limits).unwrap().0, VecRegion::default(), width).unwrap()
    }

    /// 読み書きできる所 `places` を、中身の始まりと置いた空間を一つ持つプロセス。
    fn holding(places: &[(std::ops::Range<u64>, &[u8])]) -> (Spaces<VecRegion>, ProcessId) {
        let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits32);
        for (range, bytes) in places {
            spaces.of(process).place(range, Prot::READ_WRITE, bytes).unwrap().unwrap();
        }
        (spaces, process)
    }

    fn count(page: usize) -> u64 {
        u64::try_from(page).unwrap()
    }

    fn steps() -> impl Strategy<Value = Vec<(usize, usize, Step)>> {
        let prot = || prop::sample::select(vec![Prot::NONE, Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE]);
        let step = prop_oneof![
            (prot(), any::<Option<u8>>()).prop_map(|(prot, first)| Step::Place(prot, first)),
            Just(Step::Unmap),
            prot().prop_map(Step::Protect),
            (0..PAGES, prot()).prop_map(|(at, prot)| Step::Populate(at, prot)),
            any::<u8>().prop_map(Step::Write),
        ];
        proptest::collection::vec((0..PAGES, 1..=6usize, step).prop_map(|(start, len, step)| (start, start.checked_add(len).unwrap().min(PAGES), step)), 1..24)
    }

    proptest! {
        /// 置く・外す・権限を変える・足りない所を埋める・書くの列の後、どのページの読み書きの可否も内容も、ページごとの表と同じ。
        #[test]
        fn a_space_follows_a_page_map(steps in steps(), high in any::<bool>(), seen in (0..PAGES << 3, 0..PAGES << 3)) {
            // 32 ビットの番地に収まらない所でも同じ。
            let (width, base) = if high { (AddrWidth::Bits64, 0x7FF0_0000_0000) } else { (AddrWidth::Bits32, 0x1000_0000) };
            let (mut spaces, process) = alone(Limits::DEFAULT, width);
            let mut space = spaces.of(process);
            let at = |page: usize| count(page).wrapping_mul(PAGE_BYTES).wrapping_add(base);
            let mut model: Model = [None; PAGES];
            for (start, end, step) in steps {
                let clear = model[start..end].iter().all(Option::is_none);
                match step {
                    Step::Place(prot, first) if clear => {
                        space.place(&(at(start)..at(end)), prot, first.as_slice()).unwrap().unwrap();
                        model[start..end].fill(Some((prot, 0)));
                        model[start] = Some((prot, first.unwrap_or(0)));
                    }
                    Step::Unmap => {
                        space.unmap(&(at(start)..at(end))).unwrap().unwrap();
                        model[start..end].fill(None);
                    }
                    Step::Protect(prot) => {
                        space.protect(&(at(start)..at(end)), prot).unwrap().unwrap();
                        model[start..end].iter_mut().flatten().for_each(|held| held.0 = prot);
                    }
                    Step::Populate(page, prot) if (start..end).contains(&page) && model[page].is_none() => {
                        space.populate(at(page), &(at(start)..at(end)), prot).unwrap();
                        let low = (start..page).rev().find(|below| model[*below].is_some()).map_or(start, |below| below.checked_add(1).unwrap());
                        let high = (page..end).find(|above| model[*above].is_some()).unwrap_or(end);
                        model[low..high].fill(Some((prot, 0)));
                    }
                    Step::Write(value) => {
                        // 範囲の全てが書けるときだけ、全てのページの先頭へ書く。
                        let len = usize::try_from(at(end).wrapping_sub(at(start))).unwrap();
                        let mut data = vec![0; len];
                        data.iter_mut().step_by(usize::try_from(PAGE_BYTES).unwrap()).for_each(|byte| *byte = value);
                        let writable = model[start..end].iter().all(|held| held.is_some_and(|(prot, _)| prot.allows(Access::Write)));
                        prop_assert_eq!(space.write(at(start), &data).unwrap(), writable);
                        if writable {
                            model[start..end].iter_mut().flatten().for_each(|held| held.1 = value);
                        }
                    }
                    Step::Place(..) | Step::Populate(..) => {}
                }
                for (page, held) in model.iter().enumerate() {
                    let mut bytes = [0xEE; 2];
                    let readable = held.is_some_and(|(prot, _)| prot.allows(Access::Read));
                    prop_assert_eq!(space.read(at(page), &mut bytes).unwrap(), readable);
                    prop_assert_eq!(bytes, if readable { [held.unwrap().1, 0] } else { [0xEE; 2] });
                }
                // 一ページの八分の一ごとに見た、範囲の中の置いてある所。
                let eighth = |at: usize| count(at).wrapping_mul(PAGE_BYTES >> 3).wrapping_add(base);
                let range = seen.0..seen.1;
                let placed = space.placed_between(&(eighth(range.start)..eighth(range.end))).unwrap();
                prop_assert!(placed.iter().all(|part| part.start < part.end));
                prop_assert!(placed.is_sorted_by(|below, above| below.end <= above.start));
                for part in 0..PAGES << 3 {
                    let expected = range.contains(&part) && model[part >> 3].is_some();
                    prop_assert_eq!(placed.iter().any(|held| held.contains(&eighth(part))), expected);
                    prop_assert_eq!(placed.iter().any(|held| held.contains(&eighth(part).wrapping_add(PAGE_BYTES >> 3).wrapping_sub(1))), expected);
                }
                let held = range.filter(|part| model[part >> 3].is_some()).count();
                prop_assert_eq!(space.resident_between(&(eighth(seen.0)..eighth(seen.1))).unwrap(), count(held).wrapping_mul(PAGE_BYTES >> 3));
            }
            prop_assert_eq!(space.finish(), Ok(()));
        }

        /// 同じ番地を使う幾つかのプロセスは、互いの内容を見ない。一つが終わっても、他のプロセスの内容は残る。
        #[test]
        fn spaces_do_not_see_each_other(steps in proptest::collection::vec((0..3usize, 0..PAGES, any::<Option<u8>>()), 1..40), ends in Just([0, 1, 2]).prop_shuffle()) {
            let mut spaces = Spaces::new(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default()).unwrap();
            let processes = [(); 3].map(|()| spaces.create(AddrWidth::Bits32).unwrap());
            let threads = processes.map(|process| spaces.of(process).thread().unwrap());
            let mut models: [[Option<u8>; PAGES]; 3] = [[None; PAGES]; 3];
            let at = |page: usize| count(page).wrapping_mul(PAGE_BYTES).wrapping_add(0x1000_0000);
            for (who, page, value) in steps {
                let mut space = spaces.of(processes[who]);
                match (models[who][page], value) {
                    (None, Some(value)) => space.place(&(at(page)..at(page.wrapping_add(1))), Prot::READ_WRITE, &[value]).unwrap().unwrap(),
                    (Some(_), Some(value)) => assert!(space.write(at(page), &[value]).unwrap()),
                    (Some(_), None) => space.unmap(&(at(page)..at(page.wrapping_add(1)))).unwrap().unwrap(),
                    (None, None) => {}
                }
                models[who][page] = value;
            }
            // 他のプロセスのスレッドは動かせず、そのスレッドは後で動ける。
            let refused = spaces.of(processes[0]).turn(threads[1], 1, |_| None, |_, _| ran(Why::Trap, 1));
            prop_assert_eq!(refused, Err(Abort::Broken(Broken::State("他のプロセスのスレッド"))));
            for (done, ended) in ends.into_iter().enumerate() {
                for who in ends.into_iter().skip(done) {
                    let budget = spaces.of(processes[who]).turn(threads[who], 1, |_| None, |memory, _| {
                        for (page, held) in models[who].iter().enumerate() {
                            let mut byte = [0];
                            assert_eq!(memory.load(Addr64::new(at(page)), &mut byte).ok().map(|()| byte[0]), *held);
                        }
                        ran(Why::Budget, 1)
                    });
                    prop_assert!(budget.is_ok());
                }
                prop_assert_eq!(spaces.of(processes[ended]).finish(), Ok(()));
            }
            prop_assert!(spaces.create(AddrWidth::Bits64).is_ok());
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
            let (mut spaces, process) = alone(limits, AddrWidth::Bits64);
            spaces.of(process).place(&(0x1_0000..0x1_4000), Prot::READ_WRITE, b"kept").unwrap().unwrap();
            assert_eq!(spaces.peak_bytes(), 0x4000);
            let mut space = spaces.of(process);
            refusals.extend([
                space.place(&(0x2_0000..0x2_1000), Prot::READ, &[]).unwrap().err(),
                space.unmap(&(0x1_1000..0x1_2000)).unwrap().err(),
                space.protect(&(0x1_1000..0x1_2000), Prot::READ).unwrap().err(),
                space.populate(0x4_0000, &(0x4_0000..0x4_1000), Prot::READ).err().map(|abort| match abort {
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
        assert_eq!(refusals, [maps, maps, maps, maps, backs, None, None, backs, bytes, None, None, bytes]);
    }

    /// 置いていない所だけを埋め、置いてある内容は残る。
    #[test]
    fn filling_places_only_the_holes() {
        let (mut spaces, process) = holding(&[(0x2000..0x3000, b"a"), (0x5000..0x6000, b"b")]);
        let mut space = spaces.of(process);
        assert_eq!(space.resident().unwrap(), 0x2000);
        assert_eq!(space.resident_between(&(0x2000..0x5000)).unwrap(), 0x1000);
        space.fill(&(0x1000..0x7000), Prot::READ_WRITE).unwrap();
        space.fill(&(0x2000..0x3000), Prot::READ_WRITE).unwrap();
        let mut bytes = vec![9; 0x6000];
        assert_eq!(space.resident().unwrap(), 0x6000);
        assert_eq!(space.resident_between(&(0x1800..0x2800)).unwrap(), 0x1000);
        assert_eq!(spaces.held_bytes(), 0x6000);
        let mut space = spaces.of(process);
        assert!(space.read(0x1000, &mut bytes).unwrap());
        let filled: Vec<(usize, u8)> = bytes.iter().copied().enumerate().filter(|(_, byte)| *byte != 0).collect();
        assert_eq!(filled, [(0x1000, b'a'), (0x4000, b'b')]);
        assert_eq!(space.finish(), Ok(()));
    }

    proptest! {
        /// スレッドをどの順に終わらせても、残りのスレッドは動き、アドレス空間はそのまま。最後の一つは終わらせられない。
        #[test]
        fn a_thread_ends_without_ending_the_space(order in Just([0usize, 1, 2, 3]).prop_shuffle(), kept in 1..4usize) {
            let (mut spaces, process) = holding(&[(0x1000..0x2000, b"a")]);
            let mut space = spaces.of(process);
            let threads = [(); 4].map(|()| space.thread().unwrap());
            let (left, ended) = order.split_at(kept);
            for who in ended {
                prop_assert_eq!(space.end_thread(threads[*who]), Ok(()));
                prop_assert!(space.turn(threads[*who], 1, |_| None, |_, _| ran(Why::Budget, 1)).is_err());
                prop_assert!(space.resume(threads[*who]).is_err());
            }
            for who in left {
                let done = space.turn(threads[*who], 1, |_| None, |memory, _| {
                    let mut byte = [0];
                    assert_eq!(memory.load(Addr64::new(0x1000), &mut byte).ok().map(|()| byte), Some(*b"a"));
                    ran(Why::Budget, 1)
                });
                prop_assert!(done.is_ok());
            }
            if let [last] = left {
                prop_assert_eq!(space.end_thread(threads[*last]), Err(Abort::Broken(Broken::State("最後のスレッドを終わらせた"))));
            } else {
                prop_assert_eq!(space.finish(), Ok(()));
            }
        }
    }

    /// 空の範囲は内部の状態の誤りで、空間は変わらない。
    #[test]
    fn an_empty_range_is_refused() {
        let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits64);
        let mut space = spaces.of(process);
        let empty = Err(Abort::Broken(Broken::State("空の範囲")));
        assert_eq!(space.place(&(0x1000..0x1000), Prot::READ, &[]), empty);
        assert_eq!(space.unmap(&std::ops::Range { start: 0x2000, end: 0x1000 }), empty);
        assert_eq!(space.unmap(&(0x1000..0x1000)), empty);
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
            assert_eq!(remaining(&mut Stopping(halted), Spent { steps, limit }), answer);
        }
    }

    fn ran(why: Why, steps: u64) -> Result<Ran<Why>, Broken> {
        Ok(Ran { exit: why, why, steps })
    }

    /// 命令の数を使い切ったスレッドはそのまま次へ進み、他の理由で止まったスレッドは、戻すまで進まない。
    #[test]
    fn a_thread_waits_until_it_is_resumed() {
        let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits64);
        let mut space = spaces.of(process);
        space.place(&(0x1000..0x2000), Prot::READ_WRITE, &[]).unwrap().unwrap();
        let thread = space.thread().unwrap();
        let first = space.turn(thread, 7, |_| None, |_, budget| ran(Why::Budget, budget)).unwrap();
        assert_eq!(first, Ran { exit: Why::Budget, why: Why::Budget, steps: 7 });
        // 実行の中で書いた内容は、実行の後に見える。
        let trapped = space.turn(thread, 1, |_| None, |memory, _| {
            memory.store(Addr64::new(0x1000), b"in").unwrap();
            ran(Why::Trap, 1)
        });
        assert_eq!(trapped, Ok(Ran { exit: Why::Trap, why: Why::Trap, steps: 1 }));
        let mut seen = [0; 2];
        assert!(space.read(0x1000, &mut seen).unwrap());
        assert_eq!(&seen, b"in");
        let idle = |space: &mut Space<'_, VecRegion>| assert!(matches!(space.turn(thread, 1, |_| None, |_, _| ran(Why::Trap, 1)), Err(Abort::Broken(Broken::Kernel(_)))));
        idle(&mut space);
        space.resume(thread).unwrap();
        assert!(matches!(space.resume(thread), Err(Abort::Broken(Broken::Kernel(_)))));
        // 触れられない番地で止まったスレッドも、戻すまで進まない。
        let faulted = space.turn(thread, 1, |_| None, |memory, _| {
            assert!(memory.load(Addr64::new(0x9000), &mut [0]).is_err());
            ran(Why::Fault, 0)
        });
        assert_eq!(faulted, Ok(Ran { exit: Why::Fault, why: Why::Fault, steps: 0 }));
        idle(&mut space);
        assert_eq!(space.finish(), Ok(()));
    }

    /// 実行器の障害と、理由の無いメモリの失敗は、ゲストの結果にせず実行を止める。
    #[test]
    fn a_broken_run_stops_the_process() {
        for (broken, answer) in [(Err(Broken::Executor("誤り")), Broken::Executor("誤り")), (ran(Why::Fault, 0), Broken::State("メモリの失敗の理由が無い"))] {
            let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits32);
            let mut space = spaces.of(process);
            let thread = space.thread().unwrap();
            assert_eq!(space.turn(thread, 1, |_| None, |_, _| broken), Err(Abort::Broken(answer)));
        }
        let (mut spaces, process) = alone(Limits::DEFAULT.with_threads(0), AddrWidth::Bits32);
        let mut space = spaces.of(process);
        assert_eq!(space.thread(), Err(Abort::Limit(Resource::Threads)));
        assert_eq!(space.finish(), Ok(()));
    }
}
