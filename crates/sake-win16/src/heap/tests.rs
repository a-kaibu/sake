//! 局所ヒープの試験。

use proptest::prelude::*;

use super::{Exhausted, Found, Local, Resized, Unknown, Wanted};

fn found(at: u16, size: u16) -> Found {
    Found { at: Some(at), size }
}

fn moved(handle: u16, from: Found, to: Found) -> Result<Result<Resized, Exhausted>, Unknown> {
    Ok(Ok(Resized { handle, from, to }))
}

/// 動かせる塊 (ハンドル 2、中身 4) と、固定の塊 8 と 12 が、4 バイトずつ並ぶヒープ。
fn three() -> Local {
    let mut heap = Local::new(0..0x40);
    assert_eq!((heap.movable(4), heap.fixed(4), heap.fixed(4)), (Ok(2), Ok(8), Ok(12)));
    heap
}

/// 大きさと移してよいかを並べて書く [`Local::resize`]。
trait Ask {
    fn ask(&mut self, handle: u16, size: u16, moveable: bool) -> Result<Result<Resized, Exhausted>, Unknown>;
}

impl Ask for Local {
    fn ask(&mut self, handle: u16, size: u16, moveable: bool) -> Result<Result<Resized, Exhausted>, Unknown> {
        self.resize(handle, Wanted { size, moveable })
    }
}

#[test]
fn pieces_never_meet() {
    // 決まった手順の擬似乱数で取り返しを繰り返し、生きている塊どうしが重ならないことを全て見る。
    let (first, end) = (0x101_u16, 0x400_u16);
    let mut heap = Local::new(first..end);
    let mut live: Vec<u16> = Vec::new();
    let mut seed = 1_u32;
    for _ in 0..4000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let [_, size, pick, kind] = seed.to_le_bytes();
        let size = u16::from(size);
        match kind % 4 {
            0 => live.extend(heap.fixed(size)),
            1 => live.extend(heap.movable(size)),
            2 if !live.is_empty() => assert_eq!(heap.free(live.swap_remove(usize::from(pick) % live.len())), Ok(())),
            3 if !live.is_empty() => {
                let index = usize::from(pick) % live.len();
                if let Ok(Ok(resized)) = heap.ask(live[index], size, pick % 2 == 0) {
                    assert_eq!(heap.find(resized.handle), Ok(resized.to));
                    live[index] = resized.handle;
                }
            }
            _ => {}
        }
        let mut ranges: Vec<(u32, u32)> = live.iter().filter(|handle| **handle % 4 == 2).map(|handle| (u32::from(*handle) - 2, u32::from(*handle) + 2)).collect();
        for handle in &live {
            let Ok(Found { at, size }) = heap.find(*handle) else { panic!("{handle:#x} は生きている") };
            ranges.extend(at.map(|at| (u32::from(at), u32::from(at) + u32::from(size.max(1)))));
        }
        ranges.sort_unstable();
        assert!(ranges.iter().all(|(start, stop)| start % 4 == 0 && *start >= u32::from(first) && *stop <= u32::from(end)));
        assert!(ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0), "{ranges:x?}");
        assert_eq!(ranges.len(), heap.pieces.len());
    }
    assert!(live.len() > 3);
}

#[test]
fn handles_and_addresses_are_told_apart() {
    let mut heap = Local::new(0x10..0x40);
    assert_eq!((heap.fixed(5), heap.movable(6), heap.fixed(0)), (Ok(0x10), Ok(0x1A), Ok(0x24)));
    assert_eq!((heap.find(0x10), heap.find(0x1A), heap.find(0x24)), (Ok(found(0x10, 5)), Ok(found(0x1C, 6)), Ok(found(0x24, 0))));
    // 欄の頭と、動かせる塊の中身の位置と、塊の途中は、ハンドルではない。
    for wrong in [0x18, 0x1C, 0x12, 0] {
        assert_eq!((heap.find(wrong), heap.free(wrong)), (Err(Unknown), Err(Unknown)));
        assert_eq!(heap.ask(wrong, 1, true), Err(Unknown));
    }
    assert_eq!((heap.free(0x1A), heap.free(0x1A)), (Ok(()), Err(Unknown)));
    assert_eq!((heap.fixed(12), heap.free(0x18)), (Ok(0x18), Ok(())));
    assert_eq!((heap.free(0x10), heap.free(0x24), heap.pieces.len()), (Ok(()), Ok(()), 0));
}

#[test]
fn a_full_heap_refuses() {
    let mut heap = Local::new(0x10..0x20);
    let empty = heap.clone();
    // 欄は入るが中身が入らない。
    assert_eq!((heap.movable(13), &heap), (Err(Exhausted), &empty));
    assert_eq!((heap.fixed(17), &heap), (Err(Exhausted), &empty));
    assert_eq!((heap.movable(12), heap.fixed(0), heap.movable(0)), (Ok(0x12), Err(Exhausted), Err(Exhausted)));
    let mut top = Local::new(0xFFFC..0xFFFF);
    assert_eq!((top.fixed(1), top.movable(0)), (Err(Exhausted), Err(Exhausted)));
}

#[test]
fn pieces_grow_in_place_when_they_can() {
    let mut heap = three();
    assert_eq!(heap.free(8), Ok(()));
    assert_eq!(heap.ask(2, 8, false), moved(2, found(4, 4), found(4, 8)));
    // 次の塊に当たると、ハンドルはそのままで中身が移る。
    assert_eq!(heap.ask(2, 9, false), moved(2, found(4, 8), found(16, 9)));
    // 最後の塊は終わりまで伸び、移る先を探すときは自分の場所も空きと見る。
    assert_eq!(heap.ask(2, 0x30, false), moved(2, found(16, 9), found(16, 0x30)));
    assert_eq!(heap.free(12), Ok(()));
    assert_eq!(heap.ask(2, 0x3C, false), moved(2, found(16, 0x30), found(4, 0x3C)));
    assert_eq!(heap.ask(2, 0x3D, true), Ok(Err(Exhausted)));
}

#[test]
fn locked_and_fixed_pieces_stay() {
    let mut heap = three();
    assert_eq!(heap.lock(2), Ok(found(4, 4)));
    let before = heap.clone();
    assert_eq!((heap.ask(2, 5, false), heap.ask(8, 5, false), &heap), (Ok(Err(Exhausted)), Ok(Err(Exhausted)), &before));
    // LMEM_MOVEABLE を付ければどちらも動く。固定の塊はハンドルも変わる。
    assert_eq!(heap.ask(2, 5, true), moved(2, found(4, 4), found(16, 5)));
    assert_eq!(heap.ask(8, 9, true), moved(24, found(8, 4), found(24, 9)));
    assert_eq!((heap.find(8), heap.find(24)), (Err(Unknown), Ok(found(24, 9))));
    // 錠の掛かった塊と固定の塊は、0 バイトにしても捨てない。
    assert_eq!(heap.ask(2, 0, true), moved(2, found(16, 5), found(16, 0)));
    assert_eq!(heap.ask(24, 0, true), moved(24, found(24, 9), found(24, 0)));
}

#[test]
fn discarding_keeps_the_handle() {
    let mut heap = Local::new(0..0x20);
    let gone = Found { at: None, size: 0 };
    assert_eq!((heap.movable(4), heap.movable(0)), (Ok(2), Ok(10)));
    assert_eq!(heap.ask(2, 0, false), moved(2, found(4, 4), found(4, 0)));
    assert_eq!(heap.ask(2, 0, true), moved(2, found(4, 0), gone));
    assert_eq!((heap.find(2), heap.find(10), heap.lock(2), heap.unlock(2)), (Ok(gone), Ok(gone), Ok(gone), Ok(0)));
    assert_eq!(heap.ask(2, 4, false), moved(2, gone, found(4, 4)));
    assert_eq!((heap.free(10), heap.free(2), heap.pieces.len(), heap.handles.len()), (Ok(()), Ok(()), 0, 0));
}

#[test]
fn locks_are_counted() {
    let mut heap = Local::new(0..0x20);
    assert_eq!((heap.movable(4), heap.fixed(4)), (Ok(2), Ok(8)));
    assert_eq!((heap.lock(2), heap.lock(2), heap.unlock(2), heap.unlock(2), heap.unlock(2)), (Ok(found(4, 4)), Ok(found(4, 4)), Ok(1), Ok(0), Ok(0)));
    assert_eq!((heap.lock(8), heap.unlock(8), heap.lock(4), heap.unlock(4)), (Ok(found(8, 4)), Ok(0), Err(Unknown), Err(Unknown)));
    assert!((0..300).all(|_| heap.lock(2).is_ok()));
    assert_eq!(heap.unlock(2), Ok(254));
}

/// 4 バイトずつの升と、生きている塊だけを持つ模型。
struct Model {
    first: u32,
    /// 升ごとの、使っている塊の番号。
    grains: Vec<Option<usize>>,
    live: Vec<Live>,
    made: usize,
}

#[derive(Clone, Copy, Debug)]
struct Live {
    id: usize,
    handle: u16,
    at: Option<u16>,
    size: u16,
    /// 動かせる塊の、鍵の数。
    locks: Option<u8>,
}

impl Model {
    fn new(addresses: core::ops::Range<u16>) -> Model {
        let first = u32::from(addresses.start).next_multiple_of(4);
        let grains = u32::from(addresses.end).saturating_sub(first) / 4;
        Model { first, grains: vec![None; usize::try_from(grains).unwrap()], live: Vec::new(), made: 0 }
    }

    fn count(size: u16) -> usize {
        usize::from(size).div_ceil(4).max(1)
    }

    /// `size` バイトが入る最も低い位置。`own` の升は空いているとみなす。
    fn gap(&self, size: u16, own: usize) -> Option<u16> {
        let open = |grain: &Option<usize>| grain.is_none_or(|id| id == own);
        let index = self.grains.windows(Model::count(size)).position(|run| run.iter().all(open))?;
        u16::try_from(self.first.saturating_add(u32::try_from(index).unwrap().saturating_mul(4))).ok()
    }

    fn fill(&mut self, at: u16, size: u16, id: usize) {
        let from = usize::try_from(u32::from(at).saturating_sub(self.first) / 4).unwrap();
        self.grains.iter_mut().skip(from).take(Model::count(size)).for_each(|grain| *grain = Some(id));
    }

    fn clear(&mut self, id: usize) {
        self.grains.iter_mut().filter(|grain| **grain == Some(id)).for_each(|grain| *grain = None);
    }

    fn next(&mut self) -> usize {
        self.made = self.made.saturating_add(2);
        self.made
    }

    fn fixed(&mut self, size: u16) -> Result<u16, Exhausted> {
        let id = self.next();
        let at = self.gap(size, id).ok_or(Exhausted)?;
        self.fill(at, size, id);
        self.live.push(Live { id, handle: at, at: Some(at), size, locks: None });
        Ok(at)
    }

    /// 欄は中身と別の番号 (`id + 1`) の升に置く。
    fn movable(&mut self, size: u16) -> Result<u16, Exhausted> {
        let id = self.next();
        let slot = self.gap(1, id).ok_or(Exhausted)?;
        self.fill(slot, 1, id.saturating_add(1));
        let at = if size == 0 { None } else { self.gap(size, id) };
        if at.is_none() && size != 0 {
            self.clear(id.saturating_add(1));
            return Err(Exhausted);
        }
        if let Some(at) = at {
            self.fill(at, size, id);
        }
        self.live.push(Live { id, handle: slot.saturating_add(2), at, size, locks: Some(0) });
        Ok(slot.saturating_add(2))
    }

    fn at(&self, handle: u16) -> Result<usize, Unknown> {
        self.live.iter().position(|one| one.handle == handle).ok_or(Unknown)
    }

    fn find(&self, handle: u16) -> Result<Found, Unknown> {
        self.at(handle).map(|at| Found { at: self.live[at].at, size: self.live[at].size })
    }

    fn free(&mut self, handle: u16) -> Result<(), Unknown> {
        let one = self.live.remove(self.at(handle)?);
        self.clear(one.id);
        self.clear(one.id.saturating_add(1));
        Ok(())
    }

    fn resize(&mut self, handle: u16, size: u16, moveable: bool) -> Result<Result<Resized, Exhausted>, Unknown> {
        let from = self.find(handle)?;
        let index = self.at(handle)?;
        let mut one = self.live[index];
        one.size = size;
        if size == 0 && moveable && one.locks == Some(0) {
            one.at = None;
        } else {
            let stays = one.at.filter(|at| {
                let start = usize::try_from(u32::from(*at).saturating_sub(self.first) / 4).unwrap();
                self.grains.get(start..start.saturating_add(Model::count(size))).is_some_and(|run| run.iter().all(|grain| grain.is_none_or(|id| id == one.id)))
            });
            one.at = stays.or_else(|| self.gap(size, one.id).filter(|_| moveable || one.locks == Some(0)));
            if one.at.is_none() {
                return Ok(Err(Exhausted));
            }
        }
        self.clear(one.id);
        if let Some(at) = one.at {
            self.fill(at, size, one.id);
            if one.locks.is_none() {
                one.handle = at;
            }
        }
        self.live[index] = one;
        Ok(Ok(Resized { handle: one.handle, from, to: Found { at: one.at, size } }))
    }

    fn lock(&mut self, handle: u16) -> Result<Found, Unknown> {
        let index = self.at(handle)?;
        let one = &mut self.live[index];
        if one.at.is_some() {
            one.locks = one.locks.map(|locks| locks.saturating_add(1));
        }
        self.find(handle)
    }

    fn unlock(&mut self, handle: u16) -> Result<u8, Unknown> {
        let index = self.at(handle)?;
        let one = &mut self.live[index];
        one.locks = one.locks.map(|locks| locks.saturating_sub(1));
        Ok(one.locks.unwrap_or(0))
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Fixed(u16),
    Movable(u16),
    Resize(usize, u16, bool),
    Free(usize),
    Lock(usize),
    Unlock(usize),
    /// ハンドルとは限らない値で頼む。
    Stray(u16),
}

fn step() -> impl Strategy<Value = Step> {
    let size = || prop_oneof![2 => 0..5_u16, 4 => 0..60_u16, 1 => any::<u16>()];
    let at = || 0..32_usize;
    prop_oneof![
        3 => size().prop_map(Step::Fixed),
        3 => size().prop_map(Step::Movable),
        5 => (at(), size(), any::<bool>()).prop_map(|(at, size, moveable)| Step::Resize(at, size, moveable)),
        2 => at().prop_map(Step::Free),
        2 => at().prop_map(Step::Lock),
        1 => at().prop_map(Step::Unlock),
        2 => (0..0x120_u16).prop_map(Step::Stray),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// どの順に頼んでも、塊の位置もハンドルも鍵の数も、升を並べた模型と同じ。
    #[test]
    fn the_heap_matches_a_model(first in prop_oneof![0..9_u16, 0xFF00..=u16::MAX], length in 0..0x100_u16, steps in prop::collection::vec(step(), 0..60)) {
        let addresses = first..first.saturating_add(length);
        let (mut heap, mut model) = (Local::new(addresses.clone()), Model::new(addresses));
        for step in steps {
            let chosen = |at: usize| at.checked_rem(model.live.len()).map_or(0xFFFD, |at| model.live[at].handle);
            match step {
                Step::Fixed(size) => prop_assert_eq!(heap.fixed(size), model.fixed(size)),
                Step::Movable(size) => prop_assert_eq!(heap.movable(size), model.movable(size)),
                Step::Resize(at, size, moveable) => {
                    let handle = chosen(at);
                    prop_assert_eq!(heap.ask(handle, size, moveable), model.resize(handle, size, moveable));
                }
                Step::Free(at) => {
                    let handle = chosen(at);
                    prop_assert_eq!(heap.free(handle), model.free(handle));
                }
                Step::Lock(at) => {
                    let handle = chosen(at);
                    prop_assert_eq!(heap.lock(handle), model.lock(handle));
                }
                Step::Unlock(at) => {
                    let handle = chosen(at);
                    prop_assert_eq!(heap.unlock(handle), model.unlock(handle));
                }
                Step::Stray(handle) => {
                    prop_assert_eq!(heap.find(handle), model.find(handle));
                    prop_assert_eq!(heap.lock(handle), model.lock(handle));
                    prop_assert_eq!(heap.unlock(handle), model.unlock(handle));
                }
            }
            for one in &model.live {
                prop_assert_eq!(heap.find(one.handle), model.find(one.handle));
            }
        }
    }
}
