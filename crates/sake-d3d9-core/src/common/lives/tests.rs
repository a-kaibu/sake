//! 参照と留めの数え方の性質。でたらめな順で作り、持たせ、手放して、どの時も数が持つ者の数と合うことを確かめる。

use super::{Cleanup, Counts, Freed, Link, Objects, Refused, Remains, keeper, pin, release, retain, unpin};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_ordered::{BTreeMap, BTreeSet};

/// 模型のオブジェクト。
#[derive(Clone, Debug)]
struct Thing {
    counts: Counts,
    link: Link,
    remains: Remains<u32>,
}

/// 番地からオブジェクトへの表。
#[derive(Debug, Default)]
struct Table(BTreeMap<u32, Thing>);

impl Objects for Table {
    type Memory = u32;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        self.0.get(&this).map(|thing| (thing.counts, thing.link))
    }

    fn count(&mut self, this: u32, counts: Counts) {
        self.0.get_mut(&this).expect("在るオブジェクト").counts = counts;
    }

    fn take(&mut self, this: u32) -> Result<Remains<u32>, Refused> {
        self.0.remove(&this).map(|thing| thing.remains).ok_or(Refused::Missing)
    }
}

/// ゲストのすること。番号は、できる相手の並びの中の位置 (並びの長さで割った余り)。
#[derive(Clone, Debug)]
enum Act {
    /// 装置を作る。
    Device,
    /// 装置の資源を、段の面の数と共に作る。
    Resource(usize, u8),
    /// 参照を増やす。
    Retain(usize),
    /// ゲストの持つ参照を手放す。
    Release(usize),
    /// 装置の状態のブロックを作る。
    Block(usize),
    /// 前の装置かブロックが後の資源を留める (据えた資源)。
    Pin(usize, usize),
    /// 留めを一つ外す。
    Unpin(usize),
    /// 前のオブジェクトに、後のオブジェクトの参照を持たせる (SetPrivateData)。
    Hold(usize, usize),
}

/// 模型と、ゲストの持つ参照。
#[derive(Debug, Default)]
struct World {
    table: Table,
    /// オブジェクトごとの、ゲストの持つ参照の数。
    guest: BTreeMap<u32, u32>,
    /// 次の番地。番地は使い直さない。
    next: u32,
    /// 作った領域。
    memories: BTreeSet<u32>,
    /// 返した区画と領域。
    freed: Vec<Freed<u32>>,
    /// 作ったときの持ち主。
    owners: BTreeMap<u32, u32>,
    /// 状態のブロック。留めるだけで、留められない。
    blocks: BTreeSet<u32>,
}

impl World {
    fn fresh(&mut self) -> u32 {
        self.next = self.next.saturating_add(1);
        self.next
    }

    /// 参照を持たない新しいオブジェクト。
    fn adopt(&mut self, link: Link, parts: Vec<u32>, memory: Option<u32>) -> u32 {
        let this = self.fresh();
        self.memories.extend(memory);
        self.table.0.insert(this, Thing { counts: Counts::default(), link, remains: Remains { pinned: Vec::new(), parts, memory, referenced: Vec::new() } });
        this
    }

    /// ゲストに参照を一つ渡す。
    fn give(&mut self, this: u32) {
        let refs = retain(&mut self.table, this).expect("在るオブジェクト");
        let kept = keeper(&self.table, this);
        assert_eq!(self.table.0.get(&kept).unwrap().counts.refs, refs);
        let held = self.guest.entry(kept).or_default();
        *held = held.saturating_add(1);
    }

    /// 数を持つオブジェクトの中の `at` 番目。
    fn whole(&self, at: usize) -> Option<u32> {
        let whole: Vec<u32> = self.table.0.iter().filter(|(_, thing)| !matches!(thing.link, Link::Part(_))).map(|(this, _)| *this).collect();
        whole.get(at.checked_rem(whole.len())?).copied()
    }

    /// どれかのオブジェクトの `at` 番目 (段の面も含む)。
    fn any(&self, at: usize) -> Option<u32> {
        self.table.0.keys().nth(at.checked_rem(self.table.0.len())?).copied()
    }

    fn clean(&mut self, cleanup: Cleanup<u32>) {
        self.freed.extend(cleanup.into_order());
    }

    /// 参照のある装置の `at` 番目。
    fn device(&self, at: usize) -> Option<u32> {
        let devices: Vec<u32> = self.table.0.iter().filter(|(_, thing)| thing.link == Link::Alone && thing.counts.refs != 0).map(|(this, _)| *this).collect();
        devices.get(at.checked_rem(devices.len())?).copied()
    }

    /// `act` を行う。相手が居なければ何もしない。
    fn act(&mut self, act: &Act) -> Option<()> {
        match *act {
            Act::Device => {
                let made = self.adopt(Link::Alone, Vec::new(), None);
                self.give(made);
            }
            Act::Resource(at, levels) => {
                let device = self.device(at)?;
                let memory = self.fresh();
                let made = self.adopt(Link::Owned(device), Vec::new(), Some(memory));
                let parts = (0..levels).map(|_| self.adopt(Link::Part(made), Vec::new(), None)).collect();
                self.table.0.get_mut(&made)?.remains.parts = parts;
                self.owners.insert(made, device);
                self.give(made);
            }
            Act::Block(at) => {
                let device = self.device(at)?;
                let made = self.adopt(Link::Owned(device), Vec::new(), None);
                self.owners.insert(made, device);
                self.blocks.insert(made);
                self.give(made);
            }
            Act::Retain(at) => {
                let this = self.any(at)?;
                self.give(this);
            }
            Act::Release(at) => {
                let held: Vec<u32> = self.guest.iter().filter(|(_, count)| **count != 0).map(|(this, _)| *this).collect();
                let this = *held.get(at.checked_rem(held.len())?)?;
                let before = self.table.0.get(&this).unwrap().counts.refs;
                let (left, cleanup) = release(&mut self.table, this).expect("在るオブジェクト");
                assert_eq!(left, before.saturating_sub(1));
                let count = self.guest.get_mut(&this)?;
                *count = count.saturating_sub(1);
                self.clean(cleanup);
            }
            Act::Pin(from, to) => {
                let (from, to) = (self.whole(from)?, self.any(to)?);
                // 装置とそのブロックだけが、同じ装置の資源を留める。
                let kept = keeper(&self.table, to);
                let device = self.owners.get(&kept).copied()?;
                let pins = from == device || self.blocks.contains(&from) && self.owners.get(&from) == Some(&device);
                if !pins || self.blocks.contains(&kept) {
                    return None;
                }
                pin(&mut self.table, to).expect("在るオブジェクト");
                self.table.0.get_mut(&from)?.remains.pinned.push(to);
            }
            Act::Unpin(at) => {
                let from = self.whole(at)?;
                let to = self.table.0.get_mut(&from)?.remains.pinned.pop()?;
                let cleanup = unpin(&mut self.table, to).expect("留めたオブジェクト");
                self.clean(cleanup);
            }
            Act::Hold(from, to) => {
                let (from, to) = (self.whole(from)?, self.whole(to)?);
                retain(&mut self.table, to).expect("在るオブジェクト");
                self.table.0.get_mut(&from)?.remains.referenced.push(to);
            }
        }
        Some(())
    }

    /// 持つ者を数え直した、`this` の数。
    fn recounted(&self, this: u32) -> Counts {
        let things = || self.table.0.values();
        let times = |found: &[u32]| found.iter().filter(|to| keeper(&self.table, **to) == this).count();
        let children = things().filter(|thing| thing.link == Link::Owned(this) && thing.counts.refs != 0).count();
        let held: usize = things().map(|thing| times(&thing.remains.referenced)).sum();
        let pins: usize = things().map(|thing| times(&thing.remains.pinned)).sum();
        let guest = self.guest.get(&this).copied().unwrap_or(0);
        Counts { refs: u32::try_from(children.saturating_add(held)).expect("少ない数").saturating_add(guest), pins: u32::try_from(pins).expect("少ない数") }
    }
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    let act = prop_oneof![
        1 => Just(Act::Device),
        4 => (any::<usize>(), 0u8..3).prop_map(|(at, levels)| Act::Resource(at, levels)),
        2 => any::<usize>().prop_map(Act::Block),
        2 => any::<usize>().prop_map(Act::Retain),
        6 => any::<usize>().prop_map(Act::Release),
        3 => (any::<usize>(), any::<usize>()).prop_map(|(from, to)| Act::Pin(from, to)),
        2 => any::<usize>().prop_map(Act::Unpin),
        2 => (any::<usize>(), any::<usize>()).prop_map(|(from, to)| Act::Hold(from, to)),
    ];
    vec(act, 1..60)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    /// どの時も、参照は持つ者 (ゲスト・生きた子・持たせたデータ) の数、留めは留める者の数である。在るのは、持つ者の居るものと、在るものの部分だけ。
    /// 消えたものは一度だけ返す。データを持たせていなければ、子を持ち主より先に返す。
    #[test]
    fn every_count_is_held_by_someone(acts in acts()) {
        let mut world = World::default();
        for act in &acts {
            world.act(act);
            for (this, thing) in &world.table.0 {
                if let Link::Part(whole) = thing.link {
                    prop_assert!(world.table.0.get(&whole).unwrap().remains.parts.contains(this));
                    prop_assert_eq!(thing.counts, Counts::default());
                } else {
                    prop_assert_eq!(thing.counts, world.recounted(*this), "{} の数", this);
                    prop_assert!(thing.counts != Counts::default(), "{} は誰も持たない", this);
                }
            }
        }
        let gone: Vec<u32> = world.freed.iter().map(|given| match given { Freed::Object(this) | Freed::Memory(this) => *this }).collect();
        let once: BTreeSet<u32> = gone.iter().copied().collect();
        prop_assert_eq!(once.len(), gone.len(), "二度返した");
        let alive: BTreeSet<u32> = world.table.0.iter().flat_map(|(this, thing)| [Some(*this), thing.remains.memory]).flatten().collect();
        let made: BTreeSet<u32> = (1..=world.next).collect();
        prop_assert!(alive.is_disjoint(&once));
        prop_assert_eq!(alive.union(&once).copied().collect::<BTreeSet<u32>>(), made, "返していない");
        let place = |this: u32| gone.iter().position(|given| *given == this);
        // 持たせたデータは持ち主を通る輪を作れる。輪が切れると、消えかけの子の持つ参照の先が、子の区画より先に返る。
        let looped = acts.iter().any(|act| matches!(act, Act::Hold(..)));
        for (child, owner) in world.owners.iter().filter(|_| !looped) {
            if let Some(owner) = place(*owner) {
                prop_assert!(place(*child).is_some_and(|child| child < owner), "{} が持ち主より後に残った", child);
            }
        }
    }
}

/// 持たせたデータの長い鎖も、呼び出しを重ねずに端まで消える。
#[test]
fn a_long_chain_of_held_objects_is_released() {
    let mut world = World::default();
    let mut last = world.adopt(Link::Alone, Vec::new(), None);
    world.give(last);
    for _ in 0..200_000 {
        let next = world.adopt(Link::Alone, Vec::new(), None);
        retain(&mut world.table, next).unwrap();
        world.table.0.get_mut(&last).unwrap().remains.referenced.push(next);
        last = next;
    }
    let (left, cleanup) = release(&mut world.table, 1).unwrap();
    assert_eq!((left, cleanup.into_order().len(), world.table.0.len()), (0, 200_001, 0));
}

/// 数の端では、何も変えずに拒む。
#[test]
fn a_full_count_changes_nothing() {
    let mut world = World::default();
    let device = world.adopt(Link::Alone, Vec::new(), None);
    let child = world.adopt(Link::Owned(device), Vec::new(), None);
    let full = Counts { refs: u32::MAX, pins: u32::MAX };
    world.table.count(device, full);
    assert_eq!((retain(&mut world.table, child), pin(&mut world.table, device)), (Err(Refused::Full), Err(Refused::Full)));
    assert_eq!((world.table.0.get(&device).unwrap().counts, world.table.0.get(&child).unwrap().counts), (full, Counts::default()));
    assert_eq!((unpin(&mut world.table, child), retain(&mut world.table, 9)), (Err(Refused::NotPinned), Err(Refused::Missing)));
}
