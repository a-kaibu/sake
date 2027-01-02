//! 触れるまで内容を置かないメモリを、初めから全てのページを持つ表と比べる。

#[cfg(test)]
mod demand {
    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits, ProcessId, Prot, Resource};
    use proptest::prelude::*;
    use sake_guestmem::region::{Region, VecRegion};
    use sake_process::areas::{Area, Areas, Kind, Marks};
    use sake_process::abort::Abort;
    use sake_process::demand::{Demand, Growth};
    use sake_process::space::{PAGE_BYTES, Space, Spaces};

    const PAGES: usize = 160;
    /// ページのバイト数。
    const PAGE: usize = 1 << sake_guestmem::PAGE_BITS;
    const BASE: u64 = 0x7000_0000_0000;
    const ALL: usize = PAGES << sake_guestmem::PAGE_BITS;
    /// スタックが下へ伸びられるページの数と、その幅。
    const GROWTH: usize = 2;
    const STRETCH: u64 = 2 * PAGE_BYTES;

    /// `GROWTH` ページまで伸びるスタック。
    #[derive(Clone, Copy)]
    struct Pages;

    impl Growth for Pages {
        fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool {
            let grows = area.kind == Kind::Stack && area.start.wrapping_sub(to) <= STRETCH;
            if grows {
                areas.extend_down(&(to..area.start));
            }
            grows
        }

        /// 番号 0 の所には内容が無く、他は触れたページだけを置く。
        fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort> {
            assert!(area.prot.allows(access) && area.start <= page && page < area.end && page.is_multiple_of(PAGE_BYTES));
            if area.kind == Kind::Shown(0) {
                return Ok(false);
            }
            space.populate(page, &(page..page.saturating_add(PAGE_BYTES)), area.prot).map(|()| true)
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Read(usize, usize),
        Write(usize, usize, u8),
        Touch(usize, Access),
    }

    /// プロセスが一つの実行。
    fn alone(limits: Limits) -> (Spaces<VecRegion>, ProcessId) {
        Spaces::alone(Kernel::new(InstanceId::new(1), limits).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap()
    }

    /// 1 TiB の書ける範囲だけの表。
    fn large() -> Areas {
        let mut areas = Areas::default();
        areas.insert(Area { start: BASE, end: BASE + (1 << 40), prot: Prot::READ_WRITE, kind: Kind::Private, locked: false, marks: Marks::default() });
        areas
    }

    fn address(at: usize) -> u64 {
        BASE.checked_add(u64::try_from(at).unwrap()).unwrap()
    }

    fn step() -> impl Strategy<Value = Step> {
        let place = || (0..ALL, 0..4 * PAGE);
        prop_oneof![
            place().prop_map(|(at, len)| Step::Read(at, len)),
            (place(), any::<u8>()).prop_map(|((at, len), value)| Step::Write(at, len, value)),
            (0..ALL, prop::sample::select(vec![Access::Read, Access::Write, Access::Execute])).prop_map(|(at, access)| Step::Touch(at, access)),
        ]
    }

    /// 並んだ範囲: 空きのページ数、範囲のページ数、権限、出どころ。
    fn layout() -> impl Strategy<Value = Vec<(usize, usize, Prot, Kind)>> {
        let prot = prop::sample::select(vec![Prot::NONE, Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE]);
        let kind = prop::sample::select(vec![Kind::Private, Kind::Stack, Kind::Object(1), Kind::Absent(0), Kind::Shown(0), Kind::Shown(1)]);
        prop::collection::vec((0..6_usize, prop_oneof![1..4_usize, 60..80_usize], prot, kind), 0..12)
    }

    proptest! {
        /// 写せた長さは、許されないか何も無いか内容を持てない最初のページの前までで、内容は初めから全て置いたのと同じ。
        #[test]
        fn copies_touch_what_is_used(layout in layout(), steps in prop::collection::vec(step(), 0..24)) {
            let (mut spaces, process) = alone(Limits::DEFAULT);
            let mut space = spaces.of(process);
            let (mut areas, mut model, mut bytes, mut next) = (Areas::default(), vec![None; PAGES], vec![0_u8; ALL], 0);
            for (gap, count, prot, kind) in layout {
                let start = gap.checked_add(next).unwrap();
                let end = count.checked_add(start).unwrap();
                if end > PAGES {
                    break;
                }
                areas.insert(Area { start: address(start << sake_guestmem::PAGE_BITS), end: address(end << sake_guestmem::PAGE_BITS), prot, kind, locked: false, marks: Marks::default() });
                model[start..end].fill(Some((prot, kind)));
                next = end;
            }
            // ページに触れたときの答えで、伸びるスタックは表も伸ばす
            let reach = |model: &mut Vec<Option<(Prot, Kind)>>, page: usize, access: Access| {
                if model[page].is_none()
                    && let Some(above) = (page..PAGES).find(|above| model[*above].is_some())
                    && model[above].is_some_and(|(_, kind)| kind == Kind::Stack)
                    && above.wrapping_sub(page) <= GROWTH
                {
                    let stack = model[above];
                    model[page..above].fill(stack);
                }
                model[page].is_some_and(|(prot, kind)| prot.allows(access) && !matches!(kind, Kind::Absent(_) | Kind::Shown(0)))
            };
            let copied = |model: &mut Vec<Option<(Prot, Kind)>>, at: usize, len: usize, access: Access| {
                let end = at.checked_add(len).unwrap();
                let mut to = at;
                while to < end && reach(model, to / PAGE, access) {
                    to = (to / PAGE).checked_add(1).unwrap().checked_mul(PAGE).unwrap().min(end);
                }
                to.wrapping_sub(at)
            };
            for step in steps {
                let mut demand = Demand { space: space.again(), areas: &mut areas, grow: Pages };
                match step {
                    Step::Read(at, len) => {
                        let len = len.min(ALL.wrapping_sub(at));
                        let mut out = vec![0xEE; len];
                        let done = copied(&mut model, at, len, Access::Read);
                        prop_assert_eq!(demand.copy_in(address(at), &mut out), Ok(done));
                        prop_assert_eq!(&out[..done], &bytes[at..][..done]);
                    }
                    Step::Write(at, len, value) => {
                        let len = len.min(ALL.wrapping_sub(at));
                        let done = copied(&mut model, at, len, Access::Write);
                        prop_assert_eq!(demand.copy_out(address(at), &vec![value; len]), Ok(done));
                        bytes[at..][..done].fill(value);
                    }
                    Step::Touch(at, access) => {
                        // 今できないアクセスだけが触れる
                        let placed = demand.space.read(address(at), &mut [0]).unwrap();
                        let expected = reach(&mut model, at / PAGE, access);
                        if !placed && model[at / PAGE].is_none_or(|(prot, _)| prot.allows(Access::Read)) {
                            prop_assert_eq!(demand.touch(address(at), access), Ok(expected));
                        }
                    }
                }
            }
            prop_assert_eq!(space.finish(), Ok(()));
        }
    }

    /// 触れた所の周りだけに、区切りごとに内容を置く。大きな範囲を使っても、使ったホストのメモリは触れた分だけ。
    #[test]
    fn only_the_touched_window_is_placed() {
        let ((mut spaces, process), mut areas) = (alone(Limits::DEFAULT), large());
        let mut demand = Demand { space: spaces.of(process), areas: &mut areas, grow: Pages };
        assert_eq!(demand.copy_out(BASE + (1 << 39) + 0x4_0FFF, b"ab"), Ok(2));
        assert_eq!(spaces.peak_bytes(), 64 * PAGE_BYTES);
        assert_eq!(spaces.of(process).finish(), Ok(()));
    }

    /// OS の層が内容を持つ所には、層だけが置く。周りのページは置かない。
    #[test]
    fn shown_pages_come_from_the_personality() {
        let ((mut spaces, process), mut areas) = (alone(Limits::DEFAULT), Areas::default());
        for (from, number) in [(0, 1), (4, 0)] {
            areas.insert(Area { start: BASE + from * PAGE_BYTES, end: BASE + (from + 4) * PAGE_BYTES, prot: Prot::READ, kind: Kind::Shown(number), locked: false, marks: Marks::default() });
        }
        let mut demand = Demand { space: spaces.of(process), areas: &mut areas, grow: Pages };
        assert_eq!(demand.touch(BASE + PAGE_BYTES + 5, Access::Write), Ok(false));
        assert_eq!(demand.touch(BASE + PAGE_BYTES + 5, Access::Read), Ok(true));
        assert_eq!(demand.copy_in(BASE + 3 * PAGE_BYTES, &mut [0; 2 * PAGE]), Ok(PAGE));
        // (置いたのは触れた二ページだけ)
        assert_eq!(spaces.peak_bytes(), 2 * PAGE_BYTES);
        assert_eq!(spaces.of(process).finish(), Ok(()));
    }

    /// 内容を置く資源が尽きれば、短い写しにはせずに止まる。前の部分は写っている。
    #[test]
    fn a_copy_out_of_resources_stops() {
        let ((mut spaces, process), mut areas) = (alone(Limits::DEFAULT.with_mappings(1)), large());
        let mut space = spaces.of(process);
        let mut demand = Demand { space: space.again(), areas: &mut areas, grow: Pages };
        let (edge, stopped) = (BASE + 0x3_FFFF, Err(Abort::Limit(Resource::Mappings)));
        assert_eq!(demand.copy_out(edge, b"ab"), stopped);
        let mut out = [0; 2];
        assert_eq!(demand.copy_in(edge, &mut out), stopped);
        assert_eq!(&out, b"a\0");
        assert_eq!(demand.touch(BASE - PAGE_BYTES, Access::Read), Ok(false));
        assert_eq!(demand.touch(BASE + 0x4_0000, Access::Read), Err(Abort::Limit(Resource::Mappings)));
        assert_eq!(space.finish(), Ok(()));
    }
}
