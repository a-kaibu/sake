//! 幾つもの番地に置ける内容を、内容ごとのバイトの並びと番地ごとの行き先だけの模型と比べる。

#[cfg(test)]
mod shared {
    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot};
    use proptest::prelude::*;
    use sake_core::end::Broken;
    use sake_guestmem::region::VecRegion;
    use sake_process::abort::Abort;
    use sake_process::space::{PAGE_BYTES, Shared, Spaces};

    const BASE: u64 = 0x7FF0_0000_0000;
    /// 番地のページと、内容の数と、内容のページ。
    const PLACES: usize = 8;
    const HELD: usize = 2;
    const PAGES: usize = 3;

    #[derive(Clone, Debug)]
    enum Step {
        /// 内容 `.0` のページ `.1` からを、番地のページ `.2` から `.3` ページ置く。
        Place(usize, usize, usize, usize, Prot),
        Unmap(usize, usize),
        /// 番地のページの先頭へ書く。
        Store(usize, u8),
        /// 内容のページの先頭へ、番地を通さずに書く。
        Write(usize, usize, u8),
        Release(usize),
    }

    fn step() -> impl Strategy<Value = Step> {
        let prot = prop::sample::select(vec![Prot::NONE, Prot::READ, Prot::READ_WRITE]);
        prop_oneof![
            3 => (0..HELD, 0..PAGES, 0..PLACES, 1..=PAGES, prot).prop_map(|(held, from, at, count, prot)| Step::Place(held, from, at, count, prot)),
            1 => (0..PLACES, 1..=PAGES).prop_map(|(at, count)| Step::Unmap(at, count)),
            2 => (0..PLACES, any::<u8>()).prop_map(|(at, value)| Step::Store(at, value)),
            2 => (0..HELD, 0..PAGES, any::<u8>()).prop_map(|(held, page, value)| Step::Write(held, page, value)),
            1 => (0..HELD).prop_map(Step::Release),
        ]
    }

    fn bytes(pages: usize) -> u64 {
        u64::try_from(pages).unwrap().wrapping_mul(PAGE_BYTES)
    }

    fn at(page: usize) -> u64 {
        BASE.wrapping_add(bytes(page))
    }

    /// プロセスが一つの実行。
    fn alone() -> (Spaces<VecRegion>, ProcessId) {
        Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap()
    }

    proptest! {
        #[test]
        fn shared_contents_follow_one_model(steps in prop::collection::vec(step(), 1..32)) {
            let (mut spaces, process) = alone();
            let mut space = spaces.of(process);
            let mut held: [Option<Shared>; HELD] = std::array::from_fn(|_| Some(space.share(bytes(PAGES)).unwrap().unwrap()));
            let mut contents = [[0u8; PAGES]; HELD];
            let mut places: [Option<(usize, usize, Prot)>; PLACES] = [None; PLACES];
            for step in steps {
                match step {
                    Step::Place(which, from, start, count, prot) => {
                        let end = start.checked_add(count).unwrap();
                        let fits = end <= PLACES && from.checked_add(count).unwrap() <= PAGES && places[start..end.min(PLACES)].iter().all(Option::is_none);
                        if let (Some(shared), true) = (&held[which], fits) {
                            space.place_shared(&(at(start)..at(end)), prot, shared, bytes(from)).unwrap().unwrap();
                            places[start..end].iter_mut().zip(from..).for_each(|(place, page)| *place = Some((which, page, prot)));
                        }
                    }
                    Step::Unmap(start, count) => {
                        let end = start.checked_add(count).unwrap().min(PLACES);
                        space.unmap(&(at(start)..at(end))).unwrap().unwrap();
                        places[start..end].fill(None);
                    }
                    Step::Store(place, value) => {
                        let writes = places[place].filter(|(_, _, prot)| prot.allows(Access::Write));
                        prop_assert_eq!(space.write(at(place), &[value]), Ok(writes.is_some()));
                        if let Some((which, page, _)) = writes {
                            contents[which][page] = value;
                        }
                    }
                    Step::Write(which, page, value) => {
                        if let Some(shared) = &held[which] {
                            space.write_shared(shared, bytes(page), &[value]).unwrap();
                            contents[which][page] = value;
                        }
                    }
                    Step::Release(which) => {
                        if let Some(shared) = held[which].take() {
                            space.release(shared).unwrap();
                        }
                    }
                }
                for (page, place) in places.iter().enumerate() {
                    let mut out = [0xEE; 2];
                    let shown = place.filter(|(_, _, prot)| prot.allows(Access::Read)).map(|(which, page, _)| contents[which][page]);
                    prop_assert_eq!(space.read(at(page), &mut out), Ok(shown.is_some()));
                    prop_assert_eq!(out, shown.map_or([0xEE; 2], |first| [first, 0]));
                }
                for (shared, model) in held.iter().zip(&contents) {
                    for (page, first) in model.iter().enumerate() {
                        let mut out = [0xEE; 2];
                        if let Some(shared) = shared {
                            space.read_shared(shared, bytes(page), &mut out).unwrap();
                            prop_assert_eq!(out, [*first, 0]);
                        }
                    }
                }
            }
            for shared in held.into_iter().flatten() {
                space.release(shared).unwrap();
            }
            prop_assert_eq!(space.finish(), Ok(()));
        }
    }

    /// 内容の外へ出る読み書きは、何も変えずに内部の状態の誤り。
    #[test]
    fn nothing_past_the_end_is_shared() {
        let (mut spaces, process) = alone();
        let mut space = spaces.of(process);
        let shared = space.share(PAGE_BYTES).unwrap().unwrap();
        let last = PAGE_BYTES - 1;
        let mut out = [9; 2];
        assert_eq!(space.read_shared(&shared, last, &mut out), Err(Abort::Broken(Broken::State("分け合う内容の外を読む"))));
        assert_eq!(space.write_shared(&shared, last, &[1, 2]), Err(Abort::Broken(Broken::State("分け合う内容の外へ書く"))));
        assert_eq!((space.read_shared(&shared, last, &mut out[..1]), out), (Ok(()), [0, 9]));
        space.release(shared).unwrap();
        assert_eq!(space.finish(), Ok(()));
    }

    /// 内容は作ったプロセスのもの。他のプロセスは番地へ置けず、置こうとした側の空間は変わらない。
    #[test]
    fn contents_belong_to_the_process_that_made_them() {
        let (mut spaces, maker) = alone();
        let other = spaces.create(AddrWidth::Bits64).unwrap();
        let shared = spaces.of(maker).share(PAGE_BYTES).unwrap().unwrap();
        assert!(matches!(spaces.of(other).place_shared(&(BASE..at(1)), Prot::READ, &shared, 0), Err(Abort::Broken(Broken::Kernel(_)))));
        assert!(!spaces.of(other).read(BASE, &mut [0]).unwrap());
        spaces.of(maker).release(shared).unwrap();
        assert_eq!(spaces.of(maker).finish(), Ok(()));
        assert_eq!(spaces.of(other).finish(), Ok(()));
    }
}
