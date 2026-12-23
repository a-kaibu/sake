//! 領域: 一つの Wasm の関数にまとめるブロックを決める。
//!
//! 命令を読んで解読するだけの外形 ([`Outline`]) から決め、選んだものだけを持ち上げる。領域の形は最適化の段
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
use sake_ssa::lift::{Outline, outline};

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

/// 入口 `eip` の領域のブロックの先頭 (32 ビット)。
///
/// # 契約
/// - 後: [`chosen`] の先頭。`eip` 以外は空のセグメント `empty` に触れない @test(an_access_through_an_empty_segment_faults_in_every_tier) @test(a_region_holds_only_blocks_the_tier_can_join) @test(a_loop_of_many_blocks_is_one_region)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, Empty, BlockLimit) -> Vec<u32>)]
pub fn starts<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> Vec<u32> {
    chosen::<u32, Page, _>(eip, gate, |at| {
        let part = outline(bus, at, gate, limit);
        (at == eip || !touches_empty(bus, at, gate, empty, limit)).then_some(part)
    })
}

/// 入口 `entry` の領域のブロックの先頭。`outline` は番地からのブロックの外形 (領域に入れられないブロックなら `None`)。
///
/// # 契約
/// - 後: アドレスの順に並び重ならない、`entry` から始まる先頭。どれも `entry` から領域の中の前への分岐でたどれ、`gate` の外で、終わりまでが `entry` の頁かその次の頁にある。領域の中の後ろへの分岐は `entry` へのものだけ @test(a_region_holds_only_blocks_the_tier_can_join) @test(wide_regions_hold_only_blocks_that_can_be_joined)
///
/// 篩型で絞らない: 番地はどの値でも (番地の幅で回る)
#[flux_rs::spec(fn<A, P, F>(A, Option<Gate<A>>, F) -> Vec<A>)]
pub fn chosen<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>>(entry: A, gate: Option<Gate<A>>, outline: F) -> Vec<A> {
    let near = forward::<A, P, F>(entry, gate, outline);
    // 近い順のまま、内側の周の先頭を除く。
    let inner: Vec<A> = near.iter().flat_map(|part| known(*part).filter(|target| *target <= part.start && *target != entry)).collect();
    let near: Vec<Outline<A>> = near.into_iter().filter(|part| !inner.contains(&part.start)).collect();
    let round = round(&near, entry);
    // 一つのブロックだけの周は、その module が中で繰り返す (XMM と x87 も局所変数に置いたまま)。
    let alone = near.first().is_some_and(|part| known(*part).any(|target| target == entry));
    let mut chosen = if round.len() > 1 {
        reachable(&near, entry, usize::MAX, |start| round.contains(&start))
    } else if alone {
        vec![entry]
    } else {
        reachable(&near, entry, FORWARD_MOST, |_| true)
    };
    chosen.sort_unstable();
    chosen
}

/// 命令のバイトだけで決まる行き先。
///
/// # 契約
/// - 後: 外形の targets のうち、あるもの
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<A>(Outline<A>) -> _)]
fn known<A>(part: Outline<A>) -> impl Iterator<Item = A> {
    part.targets.into_iter().flatten()
}

/// `entry` から、`entry` より高いアドレスへの分岐だけでたどれるブロックの外形 (近い順。最初は `entry`)。
///
/// # 契約
/// - 後: 最初は `entry` の外形。他は `entry` より高い、`gate` の外の、命令があって終わりまで `entry` の頁かその次の頁にある、`outline` が断らないブロックで、先頭は重ならない。ブロックは BLOCKS_MOST まで、命令は (入口を除いて) 合わせて INSTS_MOST まで @test(a_region_holds_only_blocks_the_tier_can_join) @test(wide_regions_hold_only_blocks_that_can_be_joined)
///
/// 篩型で絞らない: 番地はどの値でも (番地の幅で回る)
#[flux_rs::spec(fn<A, P, F>(A, Option<Gate<A>>, F) -> Vec<Outline<A>>)]
fn forward<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>>(entry: A, gate: Option<Gate<A>>, mut outline: F) -> Vec<Outline<A>> {
    let page = P::holding(entry);
    let near = |at: A| P::holding(at) == page || P::holding(at) == page.after();
    let mut parts: Vec<Outline<A>> = outline(entry).into_iter().collect();
    let mut left = INSTS_MOST;
    let mut next = 0usize;
    while let Some(part) = parts.get(next).copied() {
        next = next.saturating_add(1);
        for target in known(part) {
            if target <= entry || !near(target) || parts.len() >= BLOCKS_MOST || parts.iter().any(|part| part.start == target) || gate.is_some_and(|gate| gate.contains(target)) {
                continue;
            }
            let Some(part) = outline(target).filter(|part| part.insts > 0 && part.end > target) else { continue };
            // 最後の命令の最後のバイトの頁。
            let tail = target.plus(part.end.since(target).saturating_sub(1));
            if let Some(rest) = left.checked_sub(part.insts).filter(|_| near(tail)) {
                left = rest;
                parts.push(part);
            }
        }
    }
    parts
}

/// 外形 `parts` のうち、`entry` へ戻れるブロックの先頭 (`entry` を含む)。
///
/// # 契約
/// - 前: `parts` の中の `entry` 以外への後ろへの分岐は無い @caller
/// - 後: `entry` と、前への分岐だけで `entry` への分岐を持つブロックへ着くブロックの先頭 @test(a_loop_of_many_blocks_is_one_region)
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<A>(&[Outline<A>], A) -> Vec<A>)]
fn round<A: Address>(parts: &[Outline<A>], entry: A) -> Vec<A> {
    let mut order: Vec<&Outline<A>> = parts.iter().collect();
    order.sort_unstable_by_key(|part| core::cmp::Reverse(part.start));
    let mut back = vec![entry];
    // 前へ (高いアドレスへ) の分岐だけなので、アドレスの逆の順に一度見れば足りる。
    for part in order {
        if part.start != entry && known(*part).any(|target| back.contains(&target)) {
            back.push(part.start);
        }
    }
    back
}

/// 外形 `parts` のうち、`entry` から `wanted` のブロックだけを通ってたどれるものの先頭 (近い順。最初は `entry`)。
///
/// # 契約
/// - 後: `entry` と、たどれるブロックを近い順に、命令が (入口を含めて) 合わせて `most` を越えないだけ @test(a_region_holds_only_blocks_the_tier_can_join)
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<A, F>(&[Outline<A>], A, usize, F) -> Vec<A>)]
fn reachable<A: Address, F: Fn(A) -> bool>(parts: &[Outline<A>], entry: A, most: usize, wanted: F) -> Vec<A> {
    let find = |start: A| parts.iter().find(|part| part.start == start);
    let mut taken = vec![entry];
    let mut insts = find(entry).map_or(0, |part| part.insts);
    let mut next = 0usize;
    while let Some(at) = taken.get(next).copied() {
        next = next.saturating_add(1);
        for part in find(at).into_iter().copied().flat_map(known).filter_map(find) {
            let total = insts.saturating_add(part.insts);
            if !taken.contains(&part.start) && wanted(part.start) && total <= most {
                insts = total;
                taken.push(part.start);
            }
        }
    }
    taken
}
