//! 領域: 一つの Wasm の関数にまとめるブロックを決める。
//!
//! 命令を読んで解読するだけの外形 ([`sake_ssa::lift::Outline`]) から決め、選んだものだけを持ち上げる。領域の形は最適化の段
//! ([`crate::tier`]) が書ける形: ブロックは先頭のアドレスの順に並び、入口が一番低く、領域の中の分岐は前へ (高いアドレスへ)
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
use sake_ssa::lift::{Control, ControlledOutline, outline_control};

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

/// 入口 `eip` の領域のブロックの先頭。
///
/// # 契約
/// - 後: アドレスの順に並び重ならない、`eip` から始まる先頭。どれも `eip` から領域の中の前への分岐でたどれ、`gate` の外で、終わりまでが `eip` の頁かその次の頁にある。`eip` 以外は空のセグメント `empty` に触れない @test(an_access_through_an_empty_segment_faults_in_every_tier)。領域の中の後ろへの分岐は `eip` へのものだけ @test(a_region_holds_only_blocks_the_tier_can_join) @test(a_loop_of_many_blocks_is_one_region)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, Empty, BlockLimit) -> Vec<u32>)]
pub fn starts<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Vec<u32> {
    choose(forward(bus, eip, gate, empty, limit), eip).0
}

/// 既存の直接分岐の選択と、選ばれた外形。
///
/// # 契約
/// - 後: 直接分岐だけをたどった従来の領域と、内側の周の先頭を除いた外形 @test(a_region_holds_only_blocks_the_tier_can_join)
fn choose(mut near: Vec<ControlledOutline>, eip: u32) -> (Vec<u32>, Vec<ControlledOutline>) {
    // 近い順のまま、内側の周の先頭を除く。
    let inner: Vec<u32> = near.iter().flat_map(|part| known(*part).filter(|target| *target <= part.outline.start && *target != eip)).collect();
    near.retain(|part| !inner.contains(&part.outline.start));
    let round = round(&near, eip);
    // 一つのブロックだけの周は、その module が中で繰り返す (XMM と x87 も局所変数に置いたまま)。
    let alone = near.first().is_some_and(|entry| known(*entry).any(|target| target == eip));
    let mut chosen = if round.len() > 1 {
        reachable(&near, eip, usize::MAX, |start| round.contains(&start))
    } else if alone {
        vec![eip]
    } else {
        reachable(&near, eip, FORWARD_MOST, |_| true)
    };
    chosen.sort_unstable();
    (chosen, near)
}

/// 実際の ret の値が target に等しいときにだけ続ける、追加のブロック。
#[derive(Clone, Debug)]
pub(crate) struct Continuation {
    pub(crate) target: u32,
    pub(crate) returns: Vec<u32>,
}

/// 領域の先頭と、値を確かめて戻る継続番地。
#[derive(Clone, Debug)]
pub(crate) struct Selection {
    pub(crate) starts: Vec<u32>,
    pub(crate) continuation: Option<Continuation>,
}

impl Selection {
    /// 入口だけの領域。復帰先へのつなぎは持たない。
    pub(crate) fn single(eip: u32) -> Selection {
        Selection { starts: vec![eip], continuation: None }
    }
}

/// 既存の領域に、選ばれた直接 call の復帰先を高々一つ加える (入口の call を先に見る)。
/// 復帰先が入口以前か call を含むブロックの中へ同じ頁で直接分岐する場合に絞る。
/// call の実際の飛び先も ret も既存の領域にあり、継続先は他のブロックと重ならず、同じ範囲・上限を満たす。
/// ret が実際に読む番地を生成コードで照合する (継続先を仮定しない)。
///
/// # 契約
/// - 後: starts の直接分岐の領域に、検査した継続先を高々一つ加える。ret の実際の行き先を仮定しない @test(a_resume_is_not_a_static_call_target) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
/// - 変える: bus
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, Empty, BlockLimit) -> Selection)]
pub(crate) fn selection<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Selection {
    let (mut starts, near) = choose(forward(bus, eip, gate, empty, limit), eip);
    let scope = RegionScope { eip, gate, empty, limit };
    let mut continuation = None;
    for caller in near.iter().copied() {
        if !starts.contains(&caller.outline.start) { continue; }
        if let Some(plan) = continuation_for(bus, scope, caller, &starts, &near) {
            continuation = Some(plan);
            break;
        }
    }
    if let Some(plan) = &continuation {
        starts.push(plan.target);
        starts.sort_unstable();
    }
    Selection { starts, continuation }
}

/// 領域の外形を調べるときの入口、ゲート、セグメント、上限。
#[derive(Clone, Copy)]
struct RegionScope {
    eip: u32,
    gate: Option<Gate>,
    empty: Empty,
    limit: BlockLimit,
}

/// 既に選んだ caller の復帰先を加えられるときの検査済みの候補。
///
/// # 契約
/// - 前: caller は選ばれた外形である @caller
/// - 後: 同じ頁の後方分岐を持つ、重ならない復帰先と実際の ret の外形、または None @test(a_selected_inner_call_can_resume_without_selecting_its_predecessor_again) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
/// - 変える: bus
#[flux_rs::spec(fn<B>(&mut B, RegionScope, ControlledOutline, &[u32], &[ControlledOutline]) -> Option<Continuation>)]
fn continuation_for<B: Bus>(bus: &mut B, scope: RegionScope, caller: ControlledOutline, starts: &[u32], near: &[ControlledOutline]) -> Option<Continuation> {
    let RegionScope { eip, gate, empty, limit } = scope;
    if caller.control != Control::Call || starts.len() >= BLOCKS_MOST { return None; }
    let target = caller.outline.end;
    let callee = known(caller).next()?;
    if target <= eip || target >= callee || !starts.contains(&callee) || starts.contains(&target) || gate.is_some_and(|gate| gate.contains(target)) { return None; }
    let page = Page::of(eip);
    let same = |at| Page::of(at) == page || Page::of(at) == page.after();
    if !same(target) { return None; }
    let part = outline_control(bus, target, gate, limit);
    let next = part.outline;
    let backward = |at| Page::of(at) == page && (at <= eip || (caller.outline.start <= at && at < target));
    if next.insts == 0 || next.end <= target || !same(next.end.wrapping_sub(1)) || !known(part).any(backward) || touches_empty(bus, target, gate, empty, limit) { return None; }
    let mut insts = next.insts;
    let mut returns = Vec::new();
    for part in near.iter().filter(|part| starts.contains(&part.outline.start)) {
        let old = part.outline;
        if old.end <= old.start || (target < old.end && old.start < next.end) { return None; }
        insts = insts.saturating_add(old.insts);
        if part.control == Control::Return { returns.push(old.start); }
    }
    if insts > INSTS_MOST || returns.is_empty() { return None; }
    Some(Continuation { target, returns })
}

/// 命令のバイトだけで決まる行き先。
fn known(part: ControlledOutline) -> impl Iterator<Item = u32> {
    part.outline.targets.into_iter().flatten()
}

/// `eip` から、`eip` より高いアドレスへの分岐だけでたどれるブロックの外形 (近い順。最初は `eip`)。
///
/// # 契約
/// - 後: 最初は `eip` の外形。他は `eip` より高い、`gate` の外の、命令があって終わりまで `eip` の頁かその次の頁にある、空のセグメント `empty` に触れないブロックで、先頭は重ならない。ブロックは BLOCKS_MOST まで、命令は (入口を除いて) 合わせて INSTS_MOST まで @test(a_region_holds_only_blocks_the_tier_can_join)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, Empty, BlockLimit) -> Vec<ControlledOutline>)]
fn forward<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Vec<ControlledOutline> {
    let page = Page::of(eip);
    let near = |at: u32| Page::of(at) == page || Page::of(at) == page.after();
    let mut parts = vec![outline_control(bus, eip, gate, limit)];
    let mut left = INSTS_MOST;
    let mut next = 0usize;
    while let Some(part) = parts.get(next).copied() {
        next = next.saturating_add(1);
        for target in known(part) {
            if target <= eip || !near(target) || parts.len() >= BLOCKS_MOST || parts.iter().any(|part| part.outline.start == target) || gate.is_some_and(|gate| gate.contains(target)) {
                continue;
            }
            let part = outline_control(bus, target, gate, limit);
            let fits = part.outline.insts > 0 && part.outline.end > target && near(part.outline.end.wrapping_sub(1)) && !touches_empty(bus, target, gate, empty, limit);
            if let Some(rest) = left.checked_sub(part.outline.insts).filter(|_| fits) {
                left = rest;
                parts.push(part);
            }
        }
    }
    parts
}

/// 外形 `parts` のうち、`eip` へ戻れるブロックの先頭 (`eip` を含む)。
///
/// # 契約
/// - 前: `parts` の中の `eip` 以外への後ろへの分岐は無い @caller
/// - 後: `eip` と、前への分岐だけで `eip` への分岐を持つブロックへ着くブロックの先頭 @test(a_loop_of_many_blocks_is_one_region)
///
/// 篩型で絞らない: 番地はどの値でも
fn round(parts: &[ControlledOutline], eip: u32) -> Vec<u32> {
    let mut order: Vec<&ControlledOutline> = parts.iter().collect();
    order.sort_unstable_by_key(|part| core::cmp::Reverse(part.outline.start));
    let mut back = vec![eip];
    // 前へ (高いアドレスへ) の分岐だけなので、アドレスの逆の順に一度見れば足りる。
    for part in order {
        if part.outline.start != eip && known(*part).any(|target| back.contains(&target)) {
            back.push(part.outline.start);
        }
    }
    back
}

/// 外形 `parts` のうち、`eip` から `wanted` のブロックだけを通ってたどれるものの先頭 (近い順。最初は `eip`)。
///
/// # 契約
/// - 後: `eip` と、たどれるブロックを近い順に、命令が (入口を含めて) 合わせて `most` を越えないだけ @test(a_region_holds_only_blocks_the_tier_can_join)
///
/// 篩型で絞らない: 番地はどの値でも
fn reachable<F: Fn(u32) -> bool>(parts: &[ControlledOutline], eip: u32, most: usize, wanted: F) -> Vec<u32> {
    let find = |start: u32| parts.iter().find(|part| part.outline.start == start);
    let mut taken = vec![eip];
    let mut insts = find(eip).map_or(0, |part| part.outline.insts);
    let mut next = 0usize;
    while let Some(at) = taken.get(next).copied() {
        next = next.saturating_add(1);
        for part in find(at).into_iter().copied().flat_map(known).filter_map(find) {
            let total = insts.saturating_add(part.outline.insts);
            if !taken.contains(&part.outline.start) && wanted(part.outline.start) && total <= most {
                insts = total;
                taken.push(part.outline.start);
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
