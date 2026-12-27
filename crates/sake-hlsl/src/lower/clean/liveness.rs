//! 使われる命令をたどる。
use super::*;

/// `cell` の読む値の成分と、足す番号に使う値の成分。
///
/// # 契約
/// - 後: `cell` の読む値の成分と、足す番号に使う値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Cell) -> Vec<Lane>)]
pub(in crate::lower) fn reads(cell: Cell) -> Vec<Lane> {
    cell.lane().into_iter().chain(cell.index()).collect()
}

/// 文の読む成分。中の並びは見ない。
///
/// # 契約
/// - 後: 確かめる値・命令の引数・写す値の、書かれた順の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Step) -> Vec<Cell>)]
pub(in crate::lower) fn sources(step: &Step) -> Vec<Cell> {
    let mut all = Vec::new();
    all.extend(tested(step));
    match step {
        Step::Do(own) => all.extend(own.sources.concat()),
        Step::Copy(copies) => all.extend(copies.iter().map(|&(_, cell)| cell)),
        Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
    }
    all
}

/// 出力へそのまま写すだけの文の、元の成分と書き先。
///
/// # 契約
/// - 拒む: 他の文なら `None`
/// - 後: 出力か特別な出力へ写す `mov` なら、その引数と書き先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Step) -> Option<(&Vec<Cell>, &Out)>)]
pub(in crate::lower) fn posted(step: &Step) -> Option<(&Vec<Cell>, &Out)> {
    let Step::Do(own) = step else { return None };
    let out = own.only()?;
    let plain = own.op == Op::MOV && !own.saturate && own.array.is_none() && matches!(out.target, Target::Output(_) | Target::Special(_));
    own.sources.first().filter(|_| plain).map(|source| (source, out))
}

/// 命令の読む値の成分。
///
/// # 契約
/// - 後: 命令の読む値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Inst) -> Vec<Lane>)]
pub(in crate::lower) fn needs(own: &Inst) -> Vec<Lane> {
    let mut all = Vec::new();
    if own.array.is_none() {
        for &cell in own.sources.iter().flatten() {
            all.extend(reads(cell));
        }
    }
    for out in own.outs.iter().flatten() {
        if let Target::Array(_, _, index) = out.target {
            all.extend(index);
        }
    }
    all.extend(own.array.and_then(|(_, _, index)| index));
    all
}

/// 全部の並びに `body` をする。内側が先。
///
/// # 契約
/// - 後: 全部の並びに `body` をする。内側が先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>, &mut F) -> ())]
pub(in crate::lower) fn lists<F: FnMut(&mut Vec<Step>)>(steps: &mut Vec<Step>, body: &mut F) {
    for step in steps.iter_mut() {
        match step {
            Step::If { then, other, .. } => {
                lists(then, body);
                lists(other, body);
            }
            Step::Loop(own) => lists(own, body),
            Step::Switch(_, cases) => {
                for (_, own) in cases {
                    lists(own, body);
                }
            }
            Step::Do(_)
            | Step::Copy(_)
            | Step::Hole(_)
            | Step::Break
            | Step::BreakIf(..)
            | Step::Continue
            | Step::Discard(..)
            | Step::Return => {}
        }
    }
    body(steps);
}

/// 全部の文を順に見る。
///
/// # 契約
/// - 後: 全部の文を順に見る @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &mut F) -> ())]
pub(in crate::lower) fn walk<'a, F: FnMut(&'a Step)>(steps: &'a [Step], body: &mut F) {
    for step in steps {
        body(step);
        match step {
            Step::If { then, other, .. } => {
                walk(then, body);
                walk(other, body);
            }
            Step::Loop(own) => walk(own, body),
            Step::Switch(_, cases) => {
                for (_, own) in cases {
                    walk(own, body);
                }
            }
            Step::Do(_)
            | Step::Copy(_)
            | Step::Hole(_)
            | Step::Break
            | Step::BreakIf(..)
            | Step::Continue
            | Step::Discard(..)
            | Step::Return => {}
        }
    }
}

/// 文そのものが読む成分。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 文そのものが読む成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Step) -> Option<Cell>)]
pub(in crate::lower) const fn tested(step: &Step) -> Option<Cell> {
    match step {
        Step::If { test, .. } | Step::Switch(test, _) | Step::BreakIf(test, _) | Step::Discard(test, _) => Some(*test),
        Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::Loop(_) | Step::Break | Step::Continue | Step::Return => None,
    }
}

/// 穴に写しを入れ、戻らない文の後ろを除く。
///
/// # 契約
/// - 後: 穴に写しを入れ、戻らない文の後ろを除く @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>, &[Copies]) -> ())]
pub(in crate::lower) fn fill(steps: &mut Vec<Step>, holes: &[Copies]) {
    lists(steps, &mut |own| {
        let mut made = Vec::new();
        for step in own.drain(..) {
            let ends = matches!(step, Step::Break | Step::Continue | Step::Return);
            match step {
                Step::Hole(at) => {
                    if let Some(copies) = holes.get(at)
                        && !copies.is_empty()
                    {
                        made.push(Step::Copy(copies.clone()));
                    }
                }
                step @ (Step::Do(_) | Step::Copy(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return) => made.push(step),
            }
            if ends {
                break;
            }
        }
        *own = made;
    });
}
