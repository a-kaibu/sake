//! 間接の呼び出しと分岐の、実行で見た行き先を含む領域。
//!
//! 行き先は命令で決まらないので、生成したコードが実際の番地を見た行き先と比べ、等しければ領域の中で移る。違えば今まで通り領域を
//! 出るので、見た行き先が足りなくても実行の結果は変わらない。

use sake_guestmem::PageOf;
use sake_isa::Address;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_ssa::lift::{Ending, Outline};

use super::recursive::{forward_order, reaching};
use crate::region::{BLOCKS_MOST, Continuation, Finder, INSTS_MOST, Selection};

/// 一つのブロックの終わりについて覚える行き先の数の上限。
const TARGETS_MOST: usize = 4;

/// 行き先を命令で決めないブロックの先頭ごとの、実行で見た行き先。
#[derive(Debug, Default)]
pub(crate) struct Seen<A> {
    targets: BTreeMap<A, Vec<A>>,
}

impl<A: Address> Seen<A> {
    pub(crate) const fn new() -> Seen<A> {
        Seen { targets: BTreeMap::new() }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    /// 先頭 `at` のブロックが `target` へ移ったのを覚える。覚えるブロックは `most` 個まで。
    ///
    /// # 契約
    /// - 後: ブロックごとに重ならない行き先を [`TARGETS_MOST`] 個まで持つ。ブロックの数が `most` に届いていれば、新しいブロックの前に全て忘れる @test(seen_targets_stay_few_and_distinct)
    pub(crate) fn record(&mut self, at: A, target: A, most: usize) {
        if self.targets.len() >= most && !self.targets.contains_key(&at) {
            self.targets.clear();
        }
        let list = self.targets.entry(at).or_default();
        if list.len() < TARGETS_MOST && !list.contains(&target) {
            list.push(target);
        }
    }

    /// 先頭 `at` のブロックの行き先。
    fn of(&self, at: A) -> &[A] {
        // まだ見ていないブロックは、行き先が無い。
        self.targets.get(&at).map(Vec::as_slice).absent(Absent::Unset, &[])
    }

    /// 全て忘れる。
    pub(crate) fn clear(&mut self) {
        self.targets.clear();
    }
}

impl<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>> Finder<A, P, F> {
    /// 入口から直接の分岐と見た行き先をたどり、入口へ戻る周があって、見た行き先へ中で移るなら、その領域。
    ///
    /// 見た行き先が復帰で終わるブロックへ着くなら呼び出しで、復帰の行き先は呼び出しの次の番地 (一つだけ) と比べる。
    ///
    /// # 契約
    /// - 後: 先頭は `entry` から始まり重ならず、`entry` と自分への分岐を除く直接の分岐と見た行き先は後の番号へ向かう。`guards` は見た行き先か、入口へ復帰する組で一つ以上 @test(a_wide_indirect_call_loop_is_one_module)
    pub(super) fn observed(&mut self, seen: &Seen<A>) -> Option<Selection<A>> {
        let mut parts: Vec<Outline<A>> = vec![(self.outline)(self.entry)?];
        // 呼び出しの次の番地 (一つだけ)。
        let mut site = None;
        let mut next = 0usize;
        let mut left = INSTS_MOST;
        while let Some(part) = parts.get(next).copied() {
            next = next.saturating_add(1);
            let mut wanted: Vec<A> = part.targets().collect();
            if part.ending == Ending::Elsewhere && !seen.of(part.start).is_empty() {
                wanted.extend_from_slice(seen.of(part.start));
                if site.is_none() {
                    site = Some(part.end);
                    wanted.push(part.end);
                }
            }
            for target in wanted {
                if parts.len() >= BLOCKS_MOST || parts.iter().any(|part| part.start == target) {
                    continue;
                }
                if let Some(part) = self.part(target)
                    && let Some(rest) = left.checked_sub(part.insts)
                {
                    left = rest;
                    parts.push(part);
                }
            }
        }
        let mut returns: Vec<A> = Vec::new();
        for part in &parts {
            if matches!(part.ending, Ending::Return) {
                returns.push(part.start);
            }
        }
        let site = site.filter(|site| !returns.is_empty() && (*site == self.entry || parts.iter().any(|part| part.start == *site)));
        let entry = self.entry;
        // 復帰は呼び出しの次へ続く。入口へ着けるブロックを数える分岐には含め、並びの順には含めない。
        let along = |part: &Outline<A>| {
            let mut to: Vec<A> = part.targets().collect();
            if part.ending == Ending::Elsewhere {
                to.extend_from_slice(seen.of(part.start));
            }
            to
        };
        let back = reaching(&parts, entry, &[], |part| {
            let mut to = along(part);
            if part.ending == Ending::Return {
                to.extend(site);
            }
            to
        });
        parts.retain(|part| part.start == entry || back.contains(&part.start));
        if !back.contains(&entry) {
            return None;
        }
        let starts = forward_order(&parts, entry, along)?;
        returns.retain(|start| starts.contains(start));
        let mut guards: Vec<(A, A)> = Vec::new();
        for part in parts.iter().filter(|part| part.ending == Ending::Elsewhere) {
            for target in seen.of(part.start).iter().filter(|target| starts.contains(target)) {
                guards.push((part.start, *target));
            }
        }
        let mut continuation = None;
        match site {
            Some(site) if site == entry => guards.extend(returns.iter().map(|start| (*start, entry))),
            Some(site) if starts.contains(&site) && !returns.is_empty() => continuation = Some(Continuation { target: site, returns }),
            Some(_) | None => {}
        }
        if guards.is_empty() {
            return None;
        }
        Some(Selection { starts, continuation, guards, inlined: None })
    }
}

#[cfg(test)]
mod tests;
