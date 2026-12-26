//! 領域: 一つの Wasm の関数にまとめるブロックを決める。
//!
//! 命令を読んで解読するだけの外形 ([`sake_ssa::lift::Outline`]) から決め、選んだものだけを持ち上げる。領域の形は最適化の段
//! ([`crate::tier`] と [`crate::wide`]) が書ける形: ブロックは先頭のアドレスの順に並び、入口が一番低く、領域の中の分岐は前へ (高いアドレスへ)
//! か入口へ戻るものだけ。
//!
//! 選ぶのは次のどちらか:
//!
//! - 入口へ戻る周があれば、周のブロック全て。周の中ではブロックの受け渡し (状態の記憶への書き戻しと読み直し、
//!   `env.chain` の表引き) が無くなる。
//! - 周が無ければ、入口に近いブロックを [`FORWARD_MOST`] 命令まで。関数の途中 (呼び出しの戻り先) ごとに領域ができて
//!   同じブロックが何度も入るので、大きくすると翻訳の量が増えるだけで速くならない (docs/measurements.md)。
//!
//! 入口でないブロックへ戻る周 (内側の周) の先頭は入れない。その先頭が自分の領域の入口になる。

use sake_cpu::exec::{BlockLimit, Bus, Gate};
use sake_cpu::segment::Empty;
use sake_guestmem::{Page, PageOf};
use sake_isa::Address;
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::lift::{Ending, Outline, outline};

use crate::translate::touches_empty;

/// ブロックを領域にまとめるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regions {
    /// ブロックごとに一つの関数にする。
    Single,
    /// 分岐でつながるブロックを一つの関数にまとめる。
    Joined,
}

/// 一つの領域のために外形を調べるブロックの数の上限。
pub const BLOCKS_MOST: usize = 64;
/// 一つの領域のために外形を調べる命令の数の上限。
pub const INSTS_MOST: usize = 512;
/// 周の無い領域の命令の数の上限。
pub const FORWARD_MOST: usize = 32;

/// 実際の復帰の行き先が target に等しいときにだけ続ける、追加のブロック。
#[derive(Clone, Debug)]
pub(crate) struct Continuation<A = u32> {
    pub(crate) target: A,
    pub(crate) returns: Vec<A>,
}

/// 領域の先頭と、値を確かめて戻る継続番地。
#[derive(Clone, Debug)]
pub(crate) struct Selection<A = u32> {
    pub(crate) starts: Vec<A>,
    pub(crate) continuation: Option<Continuation<A>>,
}

impl<A> Selection<A> {
    /// 入口だけの領域。復帰先へのつなぎは持たない。
    pub(crate) fn single(entry: A) -> Selection<A> {
        Selection { starts: vec![entry], continuation: None }
    }
}

impl<A: PartialEq> Selection<A> {
    /// 直接の分岐でたどれるブロックの先頭 (検査して戻る継続先の他)。継続先へ移る道を書かない module のためのもの。
    pub(crate) fn direct_starts(self) -> Vec<A> {
        let Selection { mut starts, continuation } = self;
        starts.retain(|start| continuation.as_ref().is_none_or(|plan| plan.target != *start));
        starts
    }
}

/// [`chosen`] の領域のうち、入口を回るループのブロックの先頭: 入口と、直接の分岐で入口へ戻れるもの。
///
/// 戻らないブロックまで一つの module にすると、入口ごとに同じ命令を何度も翻訳する。出口は領域のどれかのブロックが変える欄の全てを
/// 書くので、ループの外へ出る所も遅くなる。
///
/// # 契約
/// - 後: 先頭はアドレスの順に並び、`entry` から始まる。どれも領域の中の分岐で `entry` へ戻れる @test(a_wide_loop_of_many_blocks_is_one_module) @test(a_wide_region_leaves_out_blocks_off_the_loop)
pub(crate) fn loop_starts<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>>(entry: A, gate: Option<Gate<A>>, mut outline: F) -> Vec<A> {
    let mut seen: Vec<Outline<A>> = Vec::new();
    let starts = chosen::<A, P, _>(entry, gate, |at| {
        let part = outline(at)?;
        seen.push(part);
        Some(part)
    })
    .direct_starts();
    let mut back = vec![entry];
    // 一回で一つ以上増えなければ、もう戻れるブロックは無い。
    for _ in 0..starts.len() {
        for part in &seen {
            if starts.contains(&part.start) && !back.contains(&part.start) && part.targets().any(|target| back.contains(&target)) {
                back.push(part.start);
            }
        }
    }
    starts.into_iter().filter(|start| back.contains(start)).collect()
}

/// 32 ビットの、入口 `eip` の領域。引数は [`sake_ssa::lift::lift`] と同じ。
///
/// # 契約
/// - 後: [`chosen`] の領域。`eip` 以外は空のセグメント `empty` に触れない @test(an_access_through_an_empty_segment_faults_in_every_tier)
/// - 変える: bus
pub(crate) fn selection<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Selection {
    chosen::<u32, Page, _>(eip, gate, |at| {
        let part = outline(bus, at, gate, limit);
        (at == eip || part.insts == 0 || !touches_empty(bus, at, gate, empty, limit)).then_some(part)
    })
}

/// [`selection`] のブロックのうち、直接の分岐でたどれるものの先頭 (検査した継続先の他)。
pub fn starts<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Vec<u32> {
    selection(bus, eip, gate, empty, limit).direct_starts()
}

/// 入口 `entry` の領域のブロックの先頭と、検査した継続先。`outline` は番地からのブロックの外形で、領域に入れられないブロックなら `None`。
///
/// 継続先は高々一つで、入口の call から順に探す。復帰先が入口以前か call を含むブロックの中へ同じ頁で直接分岐する場合に絞る。
/// call の実際の飛び先も復帰も分岐だけでできた領域にあり、継続先は他のブロックと重ならず、同じ範囲・上限を満たす。
/// 復帰が実際に移る番地は生成コードで照合する (継続先を仮定しない)。
///
/// # 契約
/// - 後: 先頭はアドレスの順に並び重ならず、`entry` から始まる。継続先の他は `entry` から領域の中の前への分岐でたどれ、どれも `gate` の外で、終わりまでが `entry` の頁かその次の頁にある。継続先の他の、領域の中の後ろへの分岐は `entry` へのものだけ @test(a_region_holds_only_blocks_the_tier_can_join) @test(a_loop_of_many_blocks_is_one_region) @test(a_resume_is_not_a_static_call_target) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
pub(crate) fn chosen<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>>(entry: A, gate: Option<Gate<A>>, outline: F) -> Selection<A> {
    let mut finder = Finder::<A, P, F> { entry, page: P::holding(entry), gate, outline };
    let near = joinable(finder.forward(), entry);
    let mut starts = direct(&near, entry);
    let mut continuation = None;
    for caller in &near {
        if starts.contains(&caller.start) {
            continuation = finder.continuation(*caller, &starts, &near);
            if continuation.is_some() {
                break;
            }
        }
    }
    if let Some(plan) = &continuation {
        starts.push(plan.target);
        starts.sort_unstable();
    }
    Selection { starts, continuation }
}

/// 外形 `near` から、内側の周の先頭を除く (近い順のまま)。
fn joinable<A: Address>(mut near: Vec<Outline<A>>, entry: A) -> Vec<Outline<A>> {
    let inner: Vec<A> = near.iter().flat_map(|part| part.targets().filter(|target| *target <= part.start && *target != entry)).collect();
    near.retain(|part| !inner.contains(&part.start));
    near
}

/// 直接の分岐だけでできた領域のブロックの先頭 (アドレスの順)。
fn direct<A: Address>(near: &[Outline<A>], entry: A) -> Vec<A> {
    let round = round(near, entry);
    // 一つのブロックだけの周は、それだけの領域にする (32 ビットの module は XMM と x87 も局所変数に置いたまま中で繰り返す)。
    let alone = near.first().is_some_and(|part| part.targets().any(|target| target == entry));
    let mut chosen = if round.len() > 1 {
        reachable(near, entry, usize::MAX, |start| round.contains(&start))
    } else if alone {
        vec![entry]
    } else {
        reachable(near, entry, FORWARD_MOST, |_| true)
    };
    chosen.sort_unstable();
    chosen
}

/// 入口と範囲と、外形の求め方。
struct Finder<A, P, F> {
    entry: A,
    /// 入口の頁。
    page: P,
    gate: Option<Gate<A>>,
    outline: F,
}

impl<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>> Finder<A, P, F> {
    /// 番地 `at` が入口の頁かその次の頁にあるか。
    fn near(&self, at: A) -> bool {
        let page = P::holding(at);
        page == self.page || page == self.page.after()
    }

    /// 入口でないブロックとして領域に入れられるなら、番地 `at` からの外形: `gate` の外で、命令があって、終わりまで入口の頁かその次の頁にある。
    fn part(&mut self, at: A) -> Option<Outline<A>> {
        if !self.near(at) || self.gate.is_some_and(|gate| gate.contains(at)) {
            return None;
        }
        let part = (self.outline)(at).filter(|part| part.insts > 0 && part.end > at)?;
        // 最後の命令の最後のバイト。
        let tail = at.plus(part.end.since(at).saturating_sub(1));
        self.near(tail).then_some(part)
    }

    /// 入口から、入口より高いアドレスへの分岐だけでたどれるブロックの外形 (近い順。最初は入口)。
    ///
    /// # 契約
    /// - 後: 入口の他は [`Finder::part`] の外形で、先頭は重ならない。ブロックは BLOCKS_MOST まで、命令は (入口を除いて) 合わせて INSTS_MOST まで @test(a_region_holds_only_blocks_the_tier_can_join)
    /// - 変える: self
    fn forward(&mut self) -> Vec<Outline<A>> {
        let mut parts: Vec<Outline<A>> = (self.outline)(self.entry).into_iter().collect();
        let mut left = INSTS_MOST;
        let mut next = 0usize;
        while let Some(part) = parts.get(next).copied() {
            next = next.saturating_add(1);
            for target in part.targets() {
                if target <= self.entry || parts.len() >= BLOCKS_MOST || parts.iter().any(|part| part.start == target) {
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
        parts
    }

    /// 選んだブロック `starts` のうちの `caller` が直接の呼び出しで終わり、その復帰先を加えられるなら、復帰先と、復帰で終わるブロック。
    ///
    /// # 契約
    /// - 前: `caller` は選ばれた外形である @caller
    /// - 後: 同じ頁の後方分岐を持つ、重ならない復帰先と実際の復帰の外形、または None @test(a_selected_inner_call_can_resume_without_selecting_its_predecessor_again) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
    /// - 変える: self
    fn continuation(&mut self, caller: Outline<A>, starts: &[A], near: &[Outline<A>]) -> Option<Continuation<A>> {
        let Ending::Call(callee) = caller.ending else { return None };
        let target = caller.end;
        if starts.len() >= BLOCKS_MOST || target <= self.entry || target >= callee || !starts.contains(&callee) || starts.contains(&target) {
            return None;
        }
        let next = self.part(target)?;
        let backward = |at: A| P::holding(at) == self.page && (at <= self.entry || (caller.start <= at && at < target));
        if !next.targets().any(backward) {
            return None;
        }
        let mut insts = next.insts;
        let mut returns = Vec::new();
        for part in near.iter().filter(|part| starts.contains(&part.start)) {
            if part.end <= part.start || (target < part.end && part.start < next.end) {
                return None;
            }
            insts = insts.saturating_add(part.insts);
            if part.ending == Ending::Return {
                returns.push(part.start);
            }
        }
        (insts <= INSTS_MOST && !returns.is_empty()).then_some(Continuation { target, returns })
    }
}

/// 外形 `parts` のうち、`entry` へ戻れるブロックの先頭 (`entry` を含む)。
///
/// # 契約
/// - 前: `parts` の中の `entry` 以外への後ろへの分岐は無い @caller
/// - 後: `entry` と、前への分岐だけで `entry` への分岐を持つブロックへ着くブロックの先頭 @test(a_loop_of_many_blocks_is_one_region)
fn round<A: Address>(parts: &[Outline<A>], entry: A) -> Vec<A> {
    let mut order: Vec<&Outline<A>> = parts.iter().collect();
    order.sort_unstable_by_key(|part| core::cmp::Reverse(part.start));
    let mut back = vec![entry];
    // 前へ (高いアドレスへ) の分岐だけなので、アドレスの逆の順に一度見れば足りる。
    for part in order {
        if part.start != entry && part.targets().any(|target| back.contains(&target)) {
            back.push(part.start);
        }
    }
    back
}

/// 外形 `parts` のうち、`entry` から `wanted` のブロックだけを通ってたどれるものの先頭 (近い順。最初は `entry`)。
///
/// # 契約
/// - 後: `entry` と、たどれるブロックを近い順に、命令が (入口を含めて) 合わせて `most` を越えないだけ @test(a_region_holds_only_blocks_the_tier_can_join)
fn reachable<A: Address, F: Fn(A) -> bool>(parts: &[Outline<A>], entry: A, most: usize, wanted: F) -> Vec<A> {
    let find = |start: A| parts.iter().find(|part| part.start == start);
    let mut taken = vec![entry];
    let mut insts = find(entry).map(|part| part.insts).absent(Absent::NotFound, 0);
    let mut next = 0usize;
    while let Some(at) = taken.get(next).copied() {
        next = next.saturating_add(1);
        for part in find(at).into_iter().copied().flat_map(Outline::targets).filter_map(find) {
            let total = insts.saturating_add(part.insts);
            if !taken.contains(&part.start) && wanted(part.start) && total <= most {
                insts = total;
                taken.push(part.start);
            }
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_cpu::segment::Selectors;
    use sake_harness::Code;

    #[test]
    fn a_resume_is_not_a_static_call_target() {
        let base = 0x1000;
        let bytes = [0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4, 0x83, 0xc0, 1, 0xc3];
        let empty = Selectors::WINDOWS.empty();
        let mut code = Code { base, bytes: &bytes };
        assert_eq!(starts(&mut code, base, None, empty, BlockLimit::MAX), vec![base, base.saturating_add(12)]);
        let selected = selection(&mut code, base, None, empty, BlockLimit::MAX);
        assert_eq!(selected.starts, vec![base, base.saturating_add(5), base.saturating_add(12)]);
        let resume = selected.continuation.unwrap();
        assert_eq!(resume.target, base.saturating_add(5));
        assert_eq!(resume.returns, vec![base.saturating_add(12)]);
        let gate = Gate { first: resume.target, last: resume.target };
        assert!(selection(&mut code, base, Some(gate), empty, BlockLimit::MAX).continuation.is_none());
        let mut jmp = bytes;
        jmp[0] = 0xe9;
        assert!(selection(&mut Code { base, bytes: &jmp }, base, None, empty, BlockLimit::MAX).continuation.is_none());
        let mut nonloop = bytes;
        nonloop[10] = 0;
        assert!(selection(&mut Code { base, bytes: &nonloop }, base, None, empty, BlockLimit::MAX).continuation.is_none());
        // 領域の入口より前へ出る場合でも、同じ頁なら復帰先だけを加える。前の番地は領域へ入れない。
        let mut earlier = vec![0xf4];
        earlier.extend(bytes);
        if let Some(disp) = earlier.get_mut(11) { *disp = 0xf4; }
        let start = base.saturating_add(1);
        let selected = selection(&mut Code { base, bytes: &earlier }, start, None, empty, BlockLimit::MAX);
        assert_eq!(selected.starts, vec![start, start.saturating_add(5), start.saturating_add(12)]);
        assert_eq!(selected.continuation.unwrap().target, start.saturating_add(5));
        let crossing = 0x1fff;
        assert!(selection(&mut Code { base: crossing, bytes: &earlier }, crossing.saturating_add(1), None, empty, BlockLimit::MAX).continuation.is_none());
    }

    #[test]
    fn a_selected_inner_call_can_resume_without_selecting_its_predecessor_again() {
        let base = 0x1000u32;
        let prefix = [0x85, 0xc0, 0x74, 0x0c, 0x90, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4];
        let mut bytes = prefix.to_vec();
        bytes.extend([0x83, 0xc0, 1, 0xc3]);
        let empty = Selectors::WINDOWS.empty();
        let mut code = Code { base, bytes: &bytes };
        let old = starts(&mut code, base, None, empty, BlockLimit::MAX);
        let target = base.saturating_add(10);
        let caller = base.saturating_add(4);
        let callee = base.saturating_add(17);
        assert!(old.contains(&caller) && old.contains(&callee) && !old.contains(&target));
        let selected = selection(&mut code, base, None, empty, BlockLimit::MAX);
        let mut expected = old.clone();
        expected.push(target);
        expected.sort_unstable();
        assert_eq!(selected.starts, expected);
        assert_eq!(selected.continuation.unwrap().target, target);
        assert!(!expected.contains(&base.saturating_add(5))); // The branch into caller remains external.
        // No extra region discovery: a callee that exceeds the old forward limit is not selected.
        let mut long = prefix.to_vec();
        long.extend([0x90; 40]);
        long.push(0xc3);
        let mut code = Code { base, bytes: &long };
        assert!(!starts(&mut code, base, None, empty, BlockLimit::MAX).contains(&callee));
        assert!(selection(&mut code, base, None, empty, BlockLimit::MAX).continuation.is_none());
    }
}
