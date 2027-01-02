//! 範囲の鍵 (Linux の fcntl の鍵)。持ち主は記述子の表 (プロセスの鍵) か、開いたもの (OFD の鍵)。
//!
//! ファイルごとの並びは Linux と同じで、持ち主は初めて鍵を持った順、持ち主の中は始めの位置の順。`F_GETLK` が答えるのは、
//! この並びで最初にぶつかる鍵。

use sake_ordered::BTreeMap;

use super::{Lock, Locked};

#[cfg(test)]
mod tests;

/// 鍵の範囲 (両端を含む)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 始めのバイト。
    pub first: u64,
    /// 終わりのバイト。
    pub last: u64,
}

impl Extent {
    const fn overlaps(self, other: Extent) -> bool {
        self.first <= other.last && other.first <= self.last
    }
}

/// 鍵の持ち主。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Owner {
    /// 記述子の表。
    Table(u64),
    /// 開いたもの。
    Open(u64),
}

/// ぶつかる鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// 種類。
    pub lock: Lock,
    /// 範囲。
    pub extent: Extent,
    /// 取ったプロセス。開いたものの鍵なら無い。
    pub pid: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Holding {
    owner: Owner,
    pid: Option<u32>,
    /// 重ならず、同じ種類が隣り合わない、始めの順の範囲。
    ranges: Vec<(Extent, Lock)>,
}

/// 持たれている範囲の鍵の全てと、待っている持ち主。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Records {
    files: BTreeMap<Locked, Vec<Holding>>,
    /// 待っている記述子の表と、待たせている持ち主。
    waiting: BTreeMap<u64, Owner>,
}

/// 行き詰まりを探す長さの上限 (Linux の `MAX_DEADLK_ITERATIONS`)。
const DEPTH: u32 = 10;

/// `ranges` の `extent` を `lock` にする。`None` は外す。
fn splice(ranges: &mut Vec<(Extent, Lock)>, extent: Extent, lock: Option<Lock>) {
    let mut next = Vec::new();
    for &(held, kind) in ranges.iter() {
        if !held.overlaps(extent) {
            next.push((held, kind));
            continue;
        }
        if held.first < extent.first {
            next.push((Extent { first: held.first, last: extent.first.saturating_sub(1) }, kind));
        }
        if held.last > extent.last {
            next.push((Extent { first: extent.last.saturating_add(1), last: held.last }, kind));
        }
    }
    if let Some(lock) = lock {
        next.push((extent, lock));
    }
    next.sort_by_key(|(held, _)| held.first);
    ranges.clear();
    for (held, kind) in next {
        match ranges.last_mut() {
            Some((last, same)) if *same == kind && last.last.saturating_add(1) >= held.first => last.last = last.last.max(held.last),
            Some(_) | None => ranges.push((held, kind)),
        }
    }
}

impl Records {
    /// 鍵の無い表。
    pub(crate) const fn new() -> Records {
        Records { files: BTreeMap::new(), waiting: BTreeMap::new() }
    }

    /// `owner` が `file` の `extent` に `lock` を持とうとするとき、ぶつかる最初の鍵。
    pub(crate) fn conflict(&self, file: Locked, owner: Owner, (extent, lock): (Extent, Lock)) -> Option<(Owner, Found)> {
        for holding in self.files.get(&file)? {
            if holding.owner == owner {
                continue;
            }
            for &(held, kind) in &holding.ranges {
                if held.overlaps(extent) && (kind == Lock::Exclusive || lock == Lock::Exclusive) {
                    return Some((holding.owner, Found { lock: kind, extent: held, pid: holding.pid }));
                }
            }
        }
        None
    }

    /// `owner` 自身の持つ、`extent` に掛かる最初の鍵。
    pub(crate) fn own(&self, file: Locked, owner: Owner, extent: Extent) -> Option<Found> {
        for holding in self.files.get(&file)? {
            if holding.owner != owner {
                continue;
            }
            for &(held, kind) in &holding.ranges {
                if held.overlaps(extent) {
                    return Some(Found { lock: kind, extent: held, pid: holding.pid });
                }
            }
        }
        None
    }

    /// `owner` の `extent` を `lock` にする。`None` は外す。ぶつかる鍵は先に [`Records::conflict`] で確かめる。
    pub(crate) fn set(&mut self, file: Locked, (owner, pid): (Owner, Option<u32>), (extent, lock): (Extent, Option<Lock>)) {
        let holdings = self.files.entry(file).or_default();
        if !holdings.iter().any(|holding| holding.owner == owner) {
            holdings.push(Holding { owner, pid, ranges: Vec::new() });
        }
        for holding in holdings.iter_mut() {
            if holding.owner == owner {
                holding.pid = pid;
                splice(&mut holding.ranges, extent, lock);
            }
        }
        holdings.retain(|holding| !holding.ranges.is_empty());
        if holdings.is_empty() {
            self.files.remove(&file);
        }
    }

    /// 持たれている範囲の鍵の、付く先と持ち主と範囲と種類の並び。
    pub(crate) fn held(&self) -> Vec<(Locked, Owner, Extent, Lock)> {
        let mut held = Vec::new();
        for (&file, holdings) in &self.files {
            for holding in holdings {
                for &(extent, lock) in &holding.ranges {
                    held.push((file, holding.owner, extent, lock));
                }
            }
        }
        held
    }

    /// `owner` の `file` の鍵を全て外す。
    pub(crate) fn forget(&mut self, file: Locked, owner: Owner) {
        self.set(file, (owner, None), (Extent { first: 0, last: u64::MAX }, None));
    }

    /// 表 `waiter` が `blocker` を待ち始める。待てば行き詰まるなら、何もせず偽。
    pub(crate) fn wait(&mut self, waiter: u64, blocker: Owner) -> bool {
        let mut at = blocker;
        for _ in 0..DEPTH {
            if at == Owner::Table(waiter) {
                return false;
            }
            let Owner::Table(table) = at else { break };
            let Some(&next) = self.waiting.get(&table) else { break };
            at = next;
        }
        self.waiting.insert(waiter, blocker);
        true
    }

    /// 表 `waiter` は待っていない。
    pub(crate) fn stop_waiting(&mut self, waiter: u64) {
        self.waiting.remove(&waiter);
    }
}
