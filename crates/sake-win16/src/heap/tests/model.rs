//! 局所ヒープの、試験の模型との比べ。

use proptest::prelude::*;

use super::super::{Exhausted, Found, Local, Resized, Unknown};
use super::Ask;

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
