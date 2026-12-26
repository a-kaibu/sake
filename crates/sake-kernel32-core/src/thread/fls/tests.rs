//! FLS の試験: 行を並べただけの表に、乱数で作った呼び出しの列を同じ順に当てる。

use super::{Cleanup, Exhausted, Fls, Index, LIMIT, Named, Turn};
use proptest::prelude::*;

/// 並べた呼び出し。
#[derive(Clone, Copy, Debug)]
enum Op {
    Alloc(u32),
    Set(u8, u32, u64),
    Free(u32),
    Forget(u8),
    ThreadEnds(u8),
    FiberEnds(u32),
    Switch(u8, u32, u32),
}

/// 三つのスレッド・三つのファイバー・小さい番号 (同じものが何度も出るように狭くする)。
fn op() -> impl Strategy<Value = Op> {
    let thread = || 0u8..3;
    let index = || 1u32..6;
    let fiber = || 1u32..4;
    prop_oneof![
        3 => prop_oneof![Just(0u32), 1u32..100].prop_map(Op::Alloc),
        5 => (thread(), index(), prop_oneof![Just(0u64), 1u64..100]).prop_map(|(thread, index, value)| Op::Set(thread, index, value)),
        2 => index().prop_map(Op::Free),
        1 => thread().prop_map(Op::Forget),
        1 => thread().prop_map(Op::ThreadEnds),
        1 => fiber().prop_map(Op::FiberEnds),
        3 => (thread(), fiber(), fiber()).prop_map(|(thread, from, to)| Op::Switch(thread, from, to)),
    ]
}

/// 欄の持ち主。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    Thread(u8),
    Fiber(u32),
}

/// 模型: 番号と関数の行、欄の行 (持ち主、作った順、番号と値)。
#[derive(Default)]
struct Plain {
    used: Vec<(u32, u32)>,
    rows: Vec<(Owner, u64, Vec<(u32, u64)>)>,
    born: u64,
}

impl Plain {
    fn row(&self, owner: Owner) -> Option<usize> {
        self.rows.iter().position(|row| row.0 == owner)
    }

    fn take(&mut self, owner: Owner) -> Option<(Owner, u64, Vec<(u32, u64)>)> {
        self.row(owner).map(|at| self.rows.remove(at))
    }

    fn cleanups(&mut self, owner: Owner) -> Vec<Cleanup> {
        let Some((_, _, mut values)) = self.take(owner) else { return Vec::new() };
        values.sort_unstable();
        values.iter().filter_map(|(index, value)| self.used.iter().find(|used| used.0 == *index && used.1 != 0).map(|used| (used.1, *value))).collect()
    }
}

fn index(raw: u32) -> Index {
    match Index::named(raw) {
        Named::Slot(index) => index,
        Named::Zero | Named::Outside => Index(1),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_plain_table(ops in prop::collection::vec(op(), 0..48)) {
        let mut fls = Fls::<u8>::default();
        let mut plain = Plain::default();
        for op in ops {
            match op {
                Op::Alloc(function) => {
                    let next = plain.used.iter().map(|used| used.0).max().unwrap_or(0).saturating_add(1);
                    plain.used.push((next, function));
                    prop_assert_eq!(fls.alloc(function).map(Index::get), Ok(next));
                }
                Op::Set(thread, at, value) => {
                    fls.set(thread, index(at), value);
                    let row = plain.row(Owner::Thread(thread)).unwrap_or_else(|| {
                        plain.rows.push((Owner::Thread(thread), plain.born, Vec::new()));
                        plain.born = plain.born.saturating_add(1);
                        plain.rows.len().saturating_sub(1)
                    });
                    if let Some((_, _, values)) = plain.rows.get_mut(row) {
                        values.retain(|held| held.0 != at);
                        if value != 0 {
                            values.push((at, value));
                        }
                    }
                }
                Op::Free(at) => {
                    let found = plain.used.iter().position(|used| used.0 == at).map(|place| plain.used.remove(place).1);
                    let expected = found.map(|function| {
                        let mut taken = Vec::new();
                        for (_, born, values) in &mut plain.rows {
                            taken.extend(values.iter().filter(|held| held.0 == at).map(|held| (*born, held.1)));
                            values.retain(|held| held.0 != at);
                        }
                        taken.sort_unstable();
                        taken.into_iter().filter(|_| function != 0).map(|(_, value)| (function, value)).collect::<Vec<Cleanup>>()
                    });
                    prop_assert_eq!(fls.free(index(at)), expected);
                }
                Op::Forget(thread) => {
                    fls.forget(thread);
                    plain.take(Owner::Thread(thread));
                }
                Op::ThreadEnds(thread) => prop_assert_eq!(fls.thread_ends(thread), plain.cleanups(Owner::Thread(thread))),
                Op::FiberEnds(record) => prop_assert_eq!(fls.fiber_ends(record), plain.cleanups(Owner::Fiber(record))),
                Op::Switch(thread, from, to) => {
                    fls.switch(thread, Turn { from, to });
                    if let Some(mut row) = plain.take(Owner::Thread(thread)) {
                        plain.take(Owner::Fiber(from));
                        row.0 = Owner::Fiber(from);
                        plain.rows.push(row);
                    }
                    if let Some(mut row) = plain.take(Owner::Fiber(to)) {
                        row.0 = Owner::Thread(thread);
                        plain.rows.push(row);
                    }
                }
            }
            for thread in 0..3 {
                for at in 1..6 {
                    let held = plain.row(Owner::Thread(thread)).and_then(|row| plain.rows.get(row)).map(|row| row.2.iter().find(|held| held.0 == at).map_or(0, |held| held.1));
                    prop_assert_eq!(fls.get(thread, index(at)), held);
                }
            }
        }
    }

    #[test]
    fn a_full_top_tells_why(hole in prop::option::of(1u32..LIMIT - 1), function: u32) {
        let mut fls = Fls::<u8>::default();
        for raw in (1..LIMIT).filter(|raw| Some(*raw) != hole) {
            fls.used.insert(Index(raw), 0);
        }
        let expected = if hole.is_some() { Exhausted::ReuseAfterTop } else { Exhausted::Full };
        prop_assert_eq!(fls.alloc(function), Err(expected));
    }

    #[test]
    fn numbers_are_named_by_range(raw in prop_oneof![0u32..3, LIMIT - 2..LIMIT + 2, any::<u32>()]) {
        let named = Index::named(raw);
        prop_assert_eq!(named == Named::Zero, raw == 0);
        prop_assert_eq!(named == Named::Outside, raw >= LIMIT);
        if let Named::Slot(index) = named {
            prop_assert_eq!(index.get(), raw);
        }
    }
}
