//! 積と和の融合。
use super::*;

/// 値 `value` を1つの命令だけで作っていれば、並び `own` の中のその命令の位置。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 値 `value` を1つの命令だけで作っていれば、並び `own` の中のその命令の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], usize) -> Option<usize>)]
pub(in crate::lower::clean) fn maker(own: &[Step], value: usize) -> Option<usize> {
    let mut found = own.iter().enumerate().filter(|(_, step)| {
        matches!(step, Step::Do(own) if own.outs.iter().flatten().any(|out| out.target == Target::Value(value)))
    });
    let (at, _) = found.next()?;
    found.next().is_none().then_some(at)
}

/// 引数 `source` が、積1つだけを読んでいれば、積の引数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 引数 `source` が、積1つだけを読んでいれば、積の引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &[Cell], Op, &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)>)]
pub(in crate::lower::clean) fn factors(own: &[Step], source: &[Cell], times: Op, uses: &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)> {
    let first = source.first()?;
    let (value, _) = first.lane()?;
    if first.absolute || source.iter().any(|cell| !cell.mates(*first)) || uses.get(&value) != Some(&source.len()) {
        return None;
    }
    let at = maker(own, value)?;
    let Some(Step::Do(made)) = own.get(at) else { return None };
    let out = made.only()?;
    let (left, right) = made.sources.first().zip(made.sources.get(1))?;
    let twice = times == Op::MUL && made.op == Op::ADD && left == right;
    if (made.op != times && !twice) || made.saturate {
        return None;
    }
    let two = vec![Cell::real(2.0); right.len()];
    let right = if twice { &two } else { right };
    let pick = |all: &[Cell], flip: bool| -> Option<Vec<Cell>> {
        source
            .iter()
            .map(|cell| {
                let (_, lane) = cell.lane()?;
                let (_, from) = out.lanes.iter().find(|(to, _)| *to == lane)?;
                let part = all.get(usize::from(*from)).copied()?;
                Some(match (flip && cell.negative, times == Op::MUL) {
                    (true, true) => part.negate(),
                    (true, false) => part.minus(),
                    (false, _) => part,
                })
            })
            .collect()
    };
    Some((at, vec![pick(left, true)?, pick(right, false)?]))
}

/// 積と和を `mad` にまとめる。
///
/// # 契約
/// - 後: 積と和を `mad` にまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn fuse(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some(Step::Do(sum)) = own.get(at) else { continue };
            let (times, plus) = match sum.op {
                Op::ADD if !sum.precise => (Op::MUL, Op::MAD),
                Op::IADD => (Op::IMUL, Op::IMAD),
                _ => continue,
            };
            let Some((left, right)) = sum.sources.first().zip(sum.sources.get(1)) else { continue };
            let found = factors(own, left, times, &uses)
                .map(|found| (found, right.clone()))
                .or_else(|| factors(own, right, times, &uses).map(|found| (found, left.clone())));
            let Some(((from, mut whole), rest)) = found else { continue };
            if from >= at {
                continue;
            }
            whole.push(rest);
            if let Some(Step::Do(sum)) = own.get_mut(at) {
                sum.op = plus;
                sum.sources = whole;
            }
            if let Some(Step::Do(gone)) = own.get_mut(from) {
                gone.outs = [None, None];
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}
