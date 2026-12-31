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

/// 定数を足した値に定数を掛ける式を、掛けた定数を足す側へまとめた `mad` にする。
/// Windows の作り方に合わせて、書く成分が 3 つ以下の式だけをまとめる。
///
/// # 契約
/// - 後: 定数を足して定数を掛ける 3 成分以下の式を、1 つの `mad` にする @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn gather(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some(Step::Do(outer)) = own.get(at) else { continue };
            let Some((from, sources)) = gathered(own, outer, &uses) else { continue };
            if from >= at {
                continue;
            }
            if let Some(Step::Do(outer)) = own.get_mut(at) {
                outer.op = Op::MAD;
                outer.sources = sources;
            }
            if let Some(Step::Do(gone)) = own.get_mut(from) {
                gone.outs = [None, None];
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}

/// 命令 `outer` がまとめられるなら、足し算の位置と、まとめた `mad` の引数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: まとめた `mad` の引数は、元の値、掛ける定数、定数の積と和 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &Inst, &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)>)]
fn gathered(own: &[Step], outer: &Inst, uses: &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)> {
    let out = outer.only()?;
    if outer.precise || !matches!(outer.op, Op::MUL | Op::MAD) || matches!(out.target, Target::Value(_)) || out.lanes.len() > 3 {
        return None;
    }
    let (left, right) = outer.sources.first().zip(outer.sources.get(1))?;
    let (value, scale) = if constants(right).is_some() { (left, right) } else { (right, left) };
    let scales = constants(scale)?;
    let added = match (outer.op, outer.sources.get(2)) {
        (Op::MAD, Some(last)) => Some(constants(last)?),
        _ => None,
    };
    if value.iter().any(|cell| !cell.bare()) {
        return None;
    }
    let (from, parts) = factors(own, value, Op::ADD, uses)?;
    let Some(Step::Do(made)) = own.get(from) else { return None };
    if made.precise {
        return None;
    }
    let (first, second) = parts.first().zip(parts.get(1))?;
    let (base, offset) = if constants(second).is_some() { (first, second) } else { (second, first) };
    let offsets = constants(offset)?;
    let mut last = Vec::new();
    for (lane, (&offset, &scale)) in offsets.iter().zip(scales.iter().cycle()).enumerate() {
        let scaled = offset * scale;
        let whole = match &added {
            Some(added) => scaled + added.get(lane).or_else(|| added.first()).copied()?,
            None => scaled,
        };
        last.push(Cell::real(whole));
    }
    Some((from, vec![base.clone(), scale.clone(), last]))
}

/// どの成分も書かれた小数なら、その値。
///
/// # 契約
/// - 拒む: 小数でない成分があれば `None`
#[flux_rs::spec(fn(&[Cell]) -> Option<Vec<f32>>)]
fn constants(cells: &[Cell]) -> Option<Vec<f32>> {
    cells.iter().map(|cell| cell.as_real()).collect()
}
