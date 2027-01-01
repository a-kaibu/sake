//! 呼び出しの並び: 短い呼び出し先の写しを、呼び出しと戻り先の間に挟んで一つの関数にする。
//!
//! 呼び出し先は別の頁にあってもよい。写しはそれぞれの呼び出しの場所に置くので、復帰の行き先は一つに決まる。復帰が実際に移る番地は
//! 生成コードで照合し、違えばそのまま領域の外へ出る。

use sake_guestmem::PageOf;
use sake_isa::Address;
use sake_ssa::lift::{Ending, Outline};

use super::{Finder, Selection};

/// 一つの並びに挟む呼び出しの数の上限 (呼び出し先の範囲の数 [`crate::abi::CALLEES_MOST`] 以下)。
const CALLS_MOST: usize = crate::abi::CALLEES_MOST;
/// 挟む呼び出し先のブロックの数の上限。
const LEAF_BLOCKS: usize = 4;
/// 挟む呼び出し先の命令の数の上限。
const LEAF_INSTS: usize = 16;

/// 並びの、ブロックごとの役。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inlined {
    /// そのブロックの復帰が照合して移る先の、並びの中の番号。
    pub(crate) resume: Vec<Option<usize>>,
    /// そのブロックが挟んだ呼び出し先の写しか。
    pub(crate) callee: Vec<bool>,
}

impl<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>> Finder<A, P, F> {
    /// 入口から、短い呼び出し先を呼ぶブロック・その写し・戻り先、と続く並び。一つも挟めなければ `None`。
    ///
    /// # 契約
    /// - 後: 先頭は入口。戻り先は入口の頁かその次の頁にあって `gate` の外。挟んだ写しの復帰は、直後の呼び出しの戻り先を指す @test(a_trace_holds_short_callees_from_other_pages) @test(inlined_calls_match_the_reference_at_every_budget)
    pub(super) fn trace(&mut self) -> Option<Selection<A>> {
        let mut block = (self.outline)(self.entry)?;
        let (mut starts, mut inlined) = (Vec::new(), Inlined { resume: Vec::new(), callee: Vec::new() });
        let mut calls = 0usize;
        loop {
            starts.push(block.start);
            inlined.resume.push(None);
            inlined.callee.push(false);
            let Ending::Call(callee) = block.ending else { break };
            if calls >= CALLS_MOST {
                break;
            }
            let Some(leaf) = self.leaf(callee) else { break };
            let Some(next) = self.part(block.end) else { break };
            calls = calls.saturating_add(1);
            let resume = starts.len().saturating_add(leaf.len());
            for part in leaf {
                starts.push(part.start);
                inlined.resume.push((part.ending == Ending::Return).then_some(resume));
                inlined.callee.push(true);
            }
            block = next;
        }
        (calls > 0).then_some(Selection { starts, continuation: None, guards: Vec::new(), inlined: Some(inlined) })
    }

    /// `callee` から前への分岐だけでたどれる、呼び出しを持たず、復帰で終わる道のある短い関数のブロック (番地の順)。
    ///
    /// # 契約
    /// - 拒む: 呼び出し・行き先の決まらない分岐・後ろへの分岐を持つか、[`LEAF_BLOCKS`] ブロックか [`LEAF_INSTS`] 命令を超えるか、`callee` の頁とその次の頁の外へ出るなら `None`
    /// - 後: 先頭が `callee` で番地の順に並ぶブロック。分岐の行き先はどれもこの中 @test(a_trace_holds_short_callees_from_other_pages)
    fn leaf(&mut self, callee: A) -> Option<Vec<Outline<A>>> {
        let page = P::holding(callee);
        let near = |at: A| P::holding(at) == page || P::holding(at) == page.after();
        let mut parts: Vec<Outline<A>> = Vec::new();
        let mut wanted = vec![callee];
        let (mut insts, mut returns) = (0usize, false);
        while let Some(at) = wanted.pop() {
            if parts.iter().any(|part| part.start == at) {
                continue;
            }
            if at < callee || !near(at) || self.gate.is_some_and(|gate| gate.contains(at)) {
                return None;
            }
            let part = (self.outline)(at).filter(|part| part.insts > 0 && part.end > at)?;
            insts = insts.saturating_add(part.insts);
            if parts.len() >= LEAF_BLOCKS || insts > LEAF_INSTS || !near(at.plus(part.end.since(at).saturating_sub(1))) {
                return None;
            }
            match part.ending {
                Ending::Return => returns = true,
                Ending::Through | Ending::Jump(_) | Ending::Fork(_) => {
                    if part.targets().any(|target| target <= part.start) {
                        return None;
                    }
                    wanted.extend(part.targets());
                }
                Ending::Call(_) | Ending::Elsewhere => return None,
            }
            parts.push(part);
        }
        parts.sort_unstable_by_key(|part| part.start);
        returns.then_some(parts)
    }
}
