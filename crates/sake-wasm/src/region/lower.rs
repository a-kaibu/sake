//! 呼び出し先が入口より低い番地にあるループ (64 ビットの領域だけ)。
//!
//! ブロックは番地の順ではなく、入口、入口より高いブロック、呼び出し先、継続先の順に並べる。領域の中の分岐は、この順で後への
//! ものと入口へのものだけが中で移る。呼び出し先は入口と同じ頁に置くので、翻訳する範囲は二頁に収まる。

use sake_guestmem::PageOf;
use sake_isa::Address;
use sake_ssa::lift::{Ending, Outline};

use super::{BLOCKS_MOST, Continuation, Finder, INSTS_MOST, Selection};

impl<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>> Finder<A, P, F> {
    /// 番地 `callee` から直接の分岐でたどれる、終わりまで入口より低い番地にあるブロック (番地の順)。
    fn below(&mut self, callee: A) -> Vec<Outline<A>> {
        let mut parts: Vec<Outline<A>> = Vec::new();
        let mut waiting = vec![callee];
        let mut left = INSTS_MOST;
        while let Some(at) = waiting.pop() {
            if at >= self.entry || P::holding(at) != self.page || parts.len() >= BLOCKS_MOST || parts.iter().any(|part| part.start == at) {
                continue;
            }
            if let Some(part) = self.part(at)
                && part.end <= self.entry
                && let Some(rest) = left.checked_sub(part.insts)
            {
                left = rest;
                waiting.extend(part.targets());
                parts.push(part);
            }
        }
        parts.sort_unstable_by_key(|part| part.start);
        parts
    }

    /// 入口より高いブロック `above` のうちの `caller` が低い番地を呼び、復帰して入口へ戻る周になるなら、その領域。
    fn lower_loop(&mut self, caller: Outline<A>, above: &[Outline<A>]) -> Option<Selection<A>> {
        let Ending::Call(callee) = caller.ending else { return None };
        let target = caller.end;
        if callee >= self.entry || target <= self.entry {
            return None;
        }
        let next = self.part(target)?;
        if above.iter().any(|part| target < part.end && part.start < next.end) {
            return None;
        }
        let below = self.below(callee);
        let mut returns: Vec<A> = Vec::new();
        for part in &below {
            if part.ending == Ending::Return {
                returns.push(part.start);
            }
        }
        let mut upper: Vec<Outline<A>> = above.to_vec();
        upper.sort_unstable_by_key(|part| part.start);
        let order: Vec<Outline<A>> = upper.into_iter().chain(below).chain([next]).collect();
        // 後のブロックから順に、入口へ戻れるものを集める (中で移る分岐は、後か入口へのものだけ)。
        let mut back = vec![self.entry];
        for part in order.iter().skip(1).rev() {
            let resumes = returns.contains(&part.start).then_some(target);
            if part.targets().chain(resumes).any(|to| back.contains(&to)) {
                back.push(part.start);
            }
        }
        // 入口は、周の呼び出しへ着けること。
        let entered = order.first().is_some_and(|entry| entry.ending == Ending::Call(callee) || entry.targets().any(|to| back.contains(&to)));
        if !entered || ![target, callee, caller.start].iter().all(|at| back.contains(at)) {
            return None;
        }
        let starts: Vec<A> = order.iter().map(|part| part.start).filter(|start| back.contains(start)).collect();
        let returns: Vec<A> = returns.into_iter().filter(|start| starts.contains(start)).collect();
        (starts.len() <= BLOCKS_MOST && !returns.is_empty()).then_some(Selection { starts, continuation: Some(Continuation { target, returns }) })
    }

    /// 入口より低い番地を呼んで入口へ戻る周の領域。呼び出しは入口から近い順に探す。
    pub(super) fn lower(&mut self) -> Option<Selection<A>> {
        let above = self.forward();
        above.iter().find_map(|caller| self.lower_loop(*caller, &above))
    }
}
