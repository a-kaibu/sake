//! 64 ビットの領域: 入口を回るループのブロックを選ぶ。
//!
//! 呼び出し先が入口より低い番地にあるループは、ブロックを番地の順ではなく、入口、入口より高いブロック、呼び出し先、継続先の順に並べる。領域の中の分岐は、この順で後への
//! ものと入口へのものだけが中で移る。呼び出し先は入口と同じ頁に置くので、翻訳する範囲は二頁に収まる。

use sake_cpu::exec::Gate;
use sake_guestmem::PageOf;
use sake_isa::Address;
use sake_ssa::lift::{Ending, Outline};

use super::{BLOCKS_MOST, Continuation, Finder, INSTS_MOST, Inner, Selection, WIDE_FORWARD_MOST, chosen, joinable, reachable};

mod observed;
mod recursive;

pub(crate) use self::observed::Seen;

/// [`chosen`] の領域のうち、入口を回るループのブロック: 入口と、直接の分岐か検査した継続先への復帰で入口へ戻れるもの。周が無ければ
/// 入口の先のブロックを少しまとめる ([`Finder::ahead`])。
///
/// ループがあるときに戻らないブロックまで一つの module にすると、入口ごとに同じ命令を何度も翻訳する。出口は領域のどれかのブロックが
/// 変える欄の全てを書くので、ループの外へ出る所も遅くなる。
///
/// 入口を自分で呼ぶ再帰は、復帰して続く所と復帰のブロックもまとめる ([`Finder::recursive`])。
///
/// 呼び出し先が入口より低い番地にある周は、番地の順ではない並びで返す (呼び出し先の低い周)。
///
/// # 契約
/// - 後: `entry` から始まる。周があれば、どれも領域の中の分岐か継続先への復帰で `entry` へ戻れる。周が無ければ入口の先のブロック。継続先が残るのは、継続先が `entry` へ戻れるときだけ @test(a_wide_loop_of_many_blocks_is_one_module) @test(a_wide_region_leaves_out_blocks_off_the_loop) @test(a_wide_loop_with_a_call_is_one_module) @test(a_wide_loop_calling_lower_code_is_one_module)
pub(crate) fn loop_selection<A: Address, P: PageOf<A>, F: FnMut(A) -> Option<Outline<A>>>(entry: A, gate: Option<Gate<A>>, targets: &Seen<A>, mut outline: F) -> Selection<A> {
    if !targets.is_empty() {
        let mut finder = Finder::<A, P, _> { entry, page: P::holding(entry), gate, outline: &mut outline };
        if let Some(selection) = finder.observed(targets) {
            return selection;
        }
    }
    let mut seen: Vec<Outline<A>> = Vec::new();
    let Selection { mut starts, continuation, guards: _, inlined: _ } = chosen::<A, P, _>(entry, gate, |at| {
        let part = outline(at)?;
        seen.push(part);
        Some(part)
    }, Inner::Looped);
    if continuation.is_none() {
        let mut finder = Finder::<A, P, _> { entry, page: P::holding(entry), gate, outline: &mut outline };
        if let Some(selection) = finder.recursive() {
            return selection;
        }
    }
    let mut back = vec![entry];
    // 一回で一つ以上増えなければ、もう戻れるブロックは無い。
    for _ in 0..starts.len() {
        for part in &seen {
            let returns = continuation.as_ref().filter(|plan| plan.returns.contains(&part.start)).map(|plan| plan.target);
            if starts.contains(&part.start) && !back.contains(&part.start) && part.targets().chain(returns).any(|target| back.contains(&target)) {
                back.push(part.start);
            }
        }
    }
    starts.retain(|start| back.contains(start));
    let continuation = continuation.filter(|plan| starts.contains(&plan.target)).map(|Continuation { target, mut returns }| {
        returns.retain(|start| starts.contains(start));
        Continuation { target, returns }
    });
    // 高い番地だけでは周が無いときは、低い番地の呼び出し先を探す。
    let alone = seen.iter().any(|part| part.start == entry && part.targets().any(|target| target == entry));
    if starts.len() == 1 && continuation.is_none() && !alone {
        let mut finder = Finder::<A, P, F> { entry, page: P::holding(entry), gate, outline };
        if let Some(selection) = finder.lower() {
            return selection;
        }
        return Selection { starts: finder.ahead(), continuation: None, guards: Vec::new(), inlined: None };
    }
    Selection { starts, continuation, guards: Vec::new(), inlined: None }
}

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
        (starts.len() <= BLOCKS_MOST && !returns.is_empty()).then_some(Selection { starts, continuation: Some(Continuation { target, returns }), guards: Vec::new(), inlined: None })
    }

    /// 入口へ戻る周が無いときの領域: 入口に近いブロックを [`WIDE_FORWARD_MOST`] 命令まで (アドレスの順)。入口でない、呼び出しで
    /// 終わるブロックは入れない。
    fn ahead(&mut self) -> Vec<A> {
        let mut near = joinable(self.forward(), self.entry, Inner::Apart);
        // 呼び出しで終わるブロックは、呼び出しを含むループの先頭でありうる。入口でなければ入れず、そこを入口にした領域に任せる。
        near.retain(|part| part.start == self.entry || !matches!(part.ending, Ending::Call(_)));
        let mut starts = reachable(&near, self.entry, WIDE_FORWARD_MOST, |_| true);
        starts.sort_unstable();
        starts
    }

    /// 入口より低い番地を呼んで入口へ戻る周の領域。呼び出しは入口から近い順に探す。
    pub(super) fn lower(&mut self) -> Option<Selection<A>> {
        let above = self.forward();
        above.iter().find_map(|caller| self.lower_loop(*caller, &above))
    }
}
