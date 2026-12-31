//! 命令をまとめて短くする。
use super::*;
mod affine;
mod ordering;
mod products;
pub(in crate::lower) use affine::gather;
pub(in crate::lower) use ordering::copies_first;
pub(in crate::lower) use products::fuse;
use products::maker;

/// 作った値を外で使わない、外から見える働きの無い繰り返しを除く。
///
/// # 契約
/// - 後: 作った値を外で使わない、外から見える働きの無い繰り返しを除く @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn still(steps: &mut Vec<Step>) {
    let mut found = true;
    while found {
        found = false;
        let all = counts(steps);
        lists(steps, &mut |own| {
            own.retain(|step| {
                let Step::Loop(body) = step else { return true };
                let inside = counts(body);
                let kept = works(body) || makes(body).iter().any(|value| all.get(value) != inside.get(value));
                found |= !kept;
                kept
            });
        });
    }
}

/// 使われない命令と成分を除く。`narrow` なら、物を読む命令の成分も減らす。
///
/// # 契約
/// - 後: 使われない命令と成分を除く。`narrow` なら、物を読む命令の成分も減らす @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>, bool) -> ())]
pub(in crate::lower) fn sweep(steps: &mut Vec<Step>, narrow: bool) {
    let keep = wanted(steps);
    lists(steps, &mut |own| {
        own.retain_mut(|step| match step {
            Step::Do(own) => narrowed(own, &keep, narrow),
            Step::Copy(copies) => {
                copies.retain(|(to, _)| keep.contains(to));
                !copies.is_empty()
            }
            Step::If { then, other, nonzero, .. } => {
                if then.is_empty() {
                    core::mem::swap(then, other);
                    *nonzero = !*nonzero;
                }
                !then.is_empty()
            }
            Step::Hole(_) | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => true,
        });
    });
}

/// 値の成分ごとの、読まれる数。
///
/// # 契約
/// - 後: 値の成分ごとの、読まれる数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> BTreeMap<usize, usize>)]
pub(in crate::lower) fn counts(steps: &[Step]) -> BTreeMap<usize, usize> {
    let mut made: BTreeMap<usize, usize> = BTreeMap::new();
    let mut add = |(value, _): Lane| {
        let slot = made.entry(value).or_default();
        *slot = slot.saturating_add(1);
    };
    walk(steps, &mut |step| {
        tested(step).into_iter().flat_map(reads).for_each(&mut add);
        match step {
            Step::Do(own) => needs(own).into_iter().for_each(&mut add),
            Step::Copy(copies) => copies.iter().flat_map(|&(_, cell)| reads(cell)).for_each(&mut add),
            Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
        }
    });
    made
}

/// 値を読むだけの `mov_sat` を、値を作る命令の印にする。
///
/// # 契約
/// - 後: 値を読むだけの `mov_sat` を、値を作る命令の印にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn clamp(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some(Step::Do(copy)) = own.get(at) else { continue };
            let ([source], Some(out)) = (copy.sources.as_slice(), copy.only()) else { continue };
            if copy.op != Op::MOV || !copy.saturate || copy.array.is_some() || source.iter().any(|cell| !cell.bare()) {
                continue;
            }
            let Some((value, _)) = source.first().and_then(|cell| cell.lane()) else { continue };
            if source.iter().any(|cell| cell.lane().is_none_or(|own| own.0 != value)) || uses.get(&value) != Some(&source.len()) {
                continue;
            }
            let Some(from) = maker(own, value) else { continue };
            let lanes: Vec<(u8, u8)> = source.iter().filter_map(|cell| cell.lane()).enumerate().map(|(to, (_, lane))| (small(to), lane)).collect();
            let out = out.clone();
            if let Some(Step::Do(made)) = own.get_mut(from)
                && from < at
                && floating(made)
                && let Some(first) = made.only_mut()
            {
                let mapped = remapped(&first.lanes, &lanes, &out.lanes);
                *first = Out { target: out.target, lanes: mapped };
                made.saturate = true;
                if let Some(Step::Do(gone)) = own.get_mut(at) {
                    gone.outs = [None, None];
                }
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}

/// 小数を答える、収められる命令か。
///
/// # 契約
/// - 後: 小数を答える、収められる命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Inst) -> bool)]
pub(super) const fn floating(own: &Inst) -> bool {
    own.fetch.is_none()
        && own.array.is_none()
        && matches!(
            own.op,
            Op::ADD | Op::MUL | Op::MAD | Op::DIV | Op::DP2 | Op::DP3 | Op::DP4 | Op::MIN | Op::MAX | Op::SQRT | Op::RSQ | Op::EXP | Op::LOG | Op::FRC
        )
}

/// 命令の成分から写し先の成分へ、直に書く形。
///
/// # 契約
/// - 後: 命令の成分から写し先の成分へ、直に書く形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[(u8, u8)], &[(u8, u8)], &[(u8, u8)]) -> Vec<(u8, u8)>)]
pub(super) fn remapped(made: &[(u8, u8)], middle: &[(u8, u8)], last: &[(u8, u8)]) -> Vec<(u8, u8)> {
    last.iter()
        .filter_map(|&(to, from)| {
            let (_, lane) = middle.iter().find(|own| own.0 == from)?;
            let (_, source) = made.iter().find(|own| own.0 == *lane)?;
            Some((to, *source))
        })
        .collect()
}

/// 出力への写しを、値を作る命令の書き先にする。
///
/// # 契約
/// - 後: 出力への写しを、値を作る命令の書き先にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn direct(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    let mut moves: BTreeMap<usize, (Target, Vec<(u8, u8)>)> = BTreeMap::new();
    let mut copied: BTreeSet<usize> = BTreeSet::new();
    walk(steps, &mut |step| {
        if let Step::Copy(copies) = step {
            copied.extend(copies.iter().map(|((value, _), _)| *value));
        }
        let Some((source, out)) = posted(step) else { return };
        let Some((value, _)) = source.first().and_then(|cell| cell.lane()) else { return };
        if source.iter().any(|cell| !cell.bare() || cell.lane().is_none_or(|own| own.0 != value)) || uses.get(&value) != Some(&source.len()) {
            return;
        }
        let lanes = out.lanes.iter().filter_map(|&(to, from)| Some((to, source.get(usize::from(from))?.lane()?.1))).collect();
        moves.insert(value, (out.target.clone(), lanes));
    });
    let mut blocked: BTreeSet<usize> = BTreeSet::new();
    walk(steps, &mut |step| {
        let Step::Do(own) = step else { return };
        for out in own.outs.iter().flatten() {
            let Target::Value(value) = out.target else { continue };
            let Some((_, lanes)) = moves.get(&value) else { continue };
            let spread = own.op.lanewise() && own.fetch.is_none() || own.op.dots();
            let twice = (0..4).any(|lane| lanes.iter().filter(|own| own.1 == lane).count() > 1);
            let turned = lanes.iter().any(|own| own.0 != own.1);
            if (twice && !spread) || (own.fetch.is_some() && turned) {
                blocked.insert(value);
            }
        }
    });
    moves.retain(|value, _| !blocked.contains(value) && !copied.contains(value));
    lists(steps, &mut |own| {
        own.retain(|step| {
            let Step::Do(own) = step else { return true };
            let ([source], Some(out)) = (own.sources.as_slice(), own.only()) else { return true };
            let value = source.first().and_then(|cell| cell.lane()).map(|own| own.0);
            !(own.op == Op::MOV && !matches!(out.target, Target::Value(_)) && value.is_some_and(|value| moves.contains_key(&value)))
        });
        for step in own {
            let Step::Do(own) = step else { continue };
            for out in own.outs.iter_mut().flatten() {
                let Target::Value(value) = out.target else { continue };
                let Some((target, lanes)) = moves.get(&value) else { continue };
                let made = lanes.iter().filter_map(|&(to, lane)| Some((to, out.lanes.iter().find(|own| own.0 == lane)?.1))).collect();
                *out = Out { target: target.clone(), lanes: made };
            }
        }
    });
}

/// 整数の符号を変えるだけの命令を、読む側の印にする。
///
/// # 契約
/// - 後: 整数の符号を変えるだけの命令を、読む側の印にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn signs(steps: &mut Vec<Step>) {
    let mut turned: BTreeMap<Lane, Cell> = BTreeMap::new();
    let mut barred: BTreeSet<Lane> = BTreeSet::new();
    walk(steps, &mut |step| {
        barred.extend(tested(step).into_iter().flat_map(reads));
        match step {
            Step::Do(own) => {
                if let (Op::INEG, Some(Out { target: Target::Value(value), lanes }), [source]) = (own.op, own.only(), own.sources.as_slice()) {
                    for &(lane, from) in lanes {
                        if let Some(&cell) = source.get(usize::from(from)) {
                            turned.insert((*value, lane), cell.minus());
                        }
                    }
                }
                if !own.op.signs() {
                    barred.extend(needs(own));
                }
                barred.extend(own.sources.iter().flatten().filter_map(|cell| cell.index()));
            }
            Step::Copy(copies) => barred.extend(copies.iter().flat_map(|&(_, cell)| reads(cell))),
            Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
        }
    });
    turned.retain(|lane, cell| !barred.contains(lane) && !matches!(cell.base, Base::Word(_)));
    let values: BTreeSet<usize> = turned.keys().map(|own| own.0).collect();
    let kept: BTreeSet<usize> = barred.iter().map(|own| own.0).filter(|value| values.contains(value)).collect();
    turned.retain(|own, _| !kept.contains(&own.0));
    lists(steps, &mut |own| {
        for step in own {
            let Step::Do(own) = step else { continue };
            for cell in own.sources.iter_mut().flatten() {
                if let Some(&other) = cell.lane().and_then(|lane| turned.get(&lane)) {
                    *cell = if cell.negative { other.minus() } else { other };
                }
            }
        }
    });
}
