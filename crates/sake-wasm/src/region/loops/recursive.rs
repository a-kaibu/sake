//! 入口を自分で呼ぶ再帰の領域。
//!
//! 呼び出しは入口の `loop` へ戻る分岐で、復帰は番地を確かめて呼び出しの次のブロックへ移るので、再帰の全体が一つの関数の中で進む。
//! 呼び出しの次のブロックから呼び出しのブロックへ戻る分岐があるので、番地の順ではなく、直接の分岐が後への向きになる順に並べる。

use sake_guestmem::PageOf;
use sake_isa::Address;
use sake_ssa::lift::{Ending, Outline};

use crate::region::{BLOCKS_MOST, Continuation, Finder, INSTS_MOST, Inner, Selection, joinable};

/// ブロック `parts` のうち、分岐 `edges` をたどって `entry` への分岐か復帰 (`returns`) へ着けるものの先頭。
pub(super) fn reaching<A: Address, E: Fn(&Outline<A>) -> Vec<A>>(parts: &[Outline<A>], entry: A, returns: &[A], edges: E) -> Vec<A> {
    let mut found: Vec<A> = returns.to_vec();
    loop {
        let before = found.len();
        for part in parts {
            if !found.contains(&part.start) && edges(part).into_iter().any(|to| to == entry || found.contains(&to)) {
                found.push(part.start);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// `parts` を、`entry` と自分への分岐を除く分岐 `edges` がいつも後への向きになる順に並べる。最初は `entry`。並べられなければ `None`。
///
/// # 契約
/// - 拒む: `entry` 以外の二つ以上のブロックを回る分岐があれば `None` @test(an_order_puts_every_branch_forward)
/// - 後: `parts` の先頭を一度ずつ並べ、`entry` と自分への分岐を除く分岐は後の番号へ向かう @test(an_order_puts_every_branch_forward)
pub(super) fn forward_order<A: Address, E: Fn(&Outline<A>) -> Vec<A>>(parts: &[Outline<A>], entry: A, edges: E) -> Option<Vec<A>> {
    let mut waiting: Vec<&Outline<A>> = parts.iter().collect();
    waiting.sort_unstable_by_key(|part| (part.start != entry, part.start));
    let mut order = Vec::with_capacity(waiting.len());
    while !waiting.is_empty() {
        let next = waiting.iter().position(|part| part.start == entry || !waiting.iter().any(|other| other.start != part.start && edges(other).contains(&part.start)))?;
        order.push(waiting.remove(next).start);
    }
    Some(order)
}

/// 直接の分岐の行き先。
pub(super) fn direct<A: Address>(part: &Outline<A>) -> Vec<A> {
    part.targets().collect()
}

impl<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>> Finder<A, P, F> {
    /// 入口を呼ぶブロックがあれば、入口と、再帰を進むブロックと、呼び出しの次のブロックと、復帰のブロックの領域。
    ///
    /// # 契約
    /// - 後: 先頭は `entry` から始まり重ならず、`entry` と自分への分岐を除く直接の分岐は後の番号へ向かう。継続先は入口を呼ぶブロックの次で、復帰のブロックは一つ以上 @test(a_wide_recursion_is_one_module)
    pub(super) fn recursive(&mut self) -> Option<Selection<A>> {
        let mut parts = joinable(self.forward(), self.entry, Inner::Looped);
        let target = parts.iter().find(|part| part.ending == Ending::Call(self.entry))?.end;
        if target <= self.entry {
            return None;
        }
        let next = self.part(target)?;
        if parts.iter().any(|part| target < part.end && part.start < next.end) {
            return None;
        }
        parts.push(next);
        let mut returns: Vec<A> = Vec::new();
        for part in &parts {
            if matches!(part.ending, Ending::Return) {
                returns.push(part.start);
            }
        }
        let found = reaching(&parts, self.entry, &returns, direct);
        parts.retain(|part| found.contains(&part.start));
        if returns.is_empty() || ![self.entry, target].iter().all(|at| found.contains(at)) {
            return None;
        }
        let insts = parts.iter().fold(0usize, |sum, part| sum.saturating_add(part.insts));
        if parts.len() > BLOCKS_MOST || insts > INSTS_MOST {
            return None;
        }
        let starts = forward_order(&parts, self.entry, direct)?;
        Some(Selection { starts, continuation: Some(Continuation { target, returns }), guards: Vec::new(), inlined: None })
    }
}

#[cfg(test)]
mod tests;
