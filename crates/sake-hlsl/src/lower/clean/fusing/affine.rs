//! 定数の掛け算と足し算の連なりを、1 つの `mad` にまとめる。
//!
//! Windows は、3 成分以下を出力へ書く式で、残りの成分が写しだけのときにまとめる。
use super::*;

/// 成分ごとの `値 * scale + offset`。定数は、まとめる間は `f64` で持ち、
/// 最後に 1 回だけ `f32` へ丸める (Windows の作る定数が、そう丸めた値と一致する)。
struct Affine {
    base: Vec<Cell>,
    scale: Vec<f64>,
    offset: Vec<f64>,
}

/// どの成分も書かれた小数なら、その値。
///
/// # 契約
/// - 拒む: 小数でない成分があれば `None`
/// - 後: 書かれた小数の値 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell]) -> Option<Vec<f64>>)]
fn constants(cells: &[Cell]) -> Option<Vec<f64>> {
    let mut values = Vec::new();
    for cell in cells {
        values.push(f64::from(cell.as_real()?));
    }
    Some(values)
}

/// 命令の引数 `part` のうち、`cells` が読む成分に当たるもの。
///
/// # 契約
/// - 拒む: 成分が引数に無ければ `None`
/// - 後: 読む成分の並びの引数 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell], &Out, &[Cell]) -> Option<Vec<Cell>>)]
fn read(cells: &[Cell], out: &Out, part: &[Cell]) -> Option<Vec<Cell>> {
    let mut found = Vec::new();
    for cell in cells {
        let (_, lane) = cell.lane()?;
        let (_, from) = out.lanes.iter().find(|(to, _)| *to == lane)?;
        found.push(part.get(usize::from(*from)).copied()?);
    }
    Some(found)
}

/// `cells` を作る命令が定数の足し算か掛け算なら、1 段ほどいた形とその命令の位置。
/// 形は、元の値、掛ける定数、足す定数。
///
/// # 契約
/// - 拒む: 値が他でも読まれるか、定数の計算でなければ `None`
/// - 後: 1 段ほどいた形 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &[Cell], usize, &BTreeMap<usize, usize>) -> Option<(usize, Affine)>)]
fn step_of(own: &[Step], cells: &[Cell], before: usize, uses: &BTreeMap<usize, usize>) -> Option<(usize, Affine)> {
    let first = cells.first()?;
    let (value, _) = first.lane()?;
    if cells.iter().any(|cell| !cell.bare() || cell.lane().is_none_or(|own| own.0 != value)) || uses.get(&value) != Some(&cells.len()) {
        return None;
    }
    let at = maker(own, value)?;
    let Some(Step::Do(made)) = own.get(at) else { return None };
    if at >= before || made.precise || made.saturate {
        return None;
    }
    let out = made.only()?;
    let (left, right) = made.sources.first().zip(made.sources.get(1))?;
    let (left, right) = (read(cells, out, left)?, read(cells, out, right)?);
    let (base, fixed) = match (constants(&left), constants(&right)) {
        (None, Some(fixed)) => (left, fixed),
        (Some(fixed), None) => (right, fixed),
        (Some(_), Some(_)) | (None, None) => return None,
    };
    let ones = vec![1.0; fixed.len()];
    let zeros = vec![0.0; fixed.len()];
    let (scale, offset) = match made.op {
        Op::ADD => (ones, fixed),
        Op::MUL => (fixed, zeros),
        Op::MAD => (fixed, constants(&read(cells, out, made.sources.get(2)?)?)?),
        _ => return None,
    };
    Some((at, Affine { base, scale, offset }))
}

/// 出力へ書く命令 `outer` の連なりをまとめた `mad` の引数と、要らなくなる命令の位置。
///
/// # 契約
/// - 拒む: まとめるものが無ければ `None`
/// - 後: まとめた `mad` の引数は、元の値、掛ける定数、足す定数 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], usize, &BTreeMap<usize, usize>) -> Option<(Vec<usize>, Vec<Vec<Cell>>)>)]
fn gathered(own: &[Step], at: usize, uses: &BTreeMap<usize, usize>) -> Option<(Vec<usize>, Vec<Vec<Cell>>)> {
    let Some(Step::Do(outer)) = own.get(at) else { return None };
    let out = outer.only()?;
    if outer.precise || outer.saturate || !matches!(outer.op, Op::MUL | Op::MAD) || matches!(out.target, Target::Value(_)) || out.lanes.len() > 3 {
        return None;
    }
    if !alone(own, at, &out.target) {
        return None;
    }
    let (left, right) = outer.sources.first().zip(outer.sources.get(1))?;
    let (mut value, scale) = match (constants(left), constants(right)) {
        (None, Some(fixed)) => (left.clone(), fixed),
        (Some(fixed), None) => (right.clone(), fixed),
        (Some(_), Some(_)) | (None, None) => return None,
    };
    let offset = match outer.op {
        Op::MAD => constants(outer.sources.get(2)?)?,
        _ => vec![0.0; scale.len()],
    };
    let mut chain: Vec<Affine> = Vec::new();
    let mut gone = Vec::new();
    let mut before = at;
    while let Some((from, part)) = step_of(own, &value, before, uses) {
        value.clone_from(&part.base);
        before = from;
        gone.push(from);
        chain.push(part);
    }
    let mut inner = chain.pop()?;
    while let Some(next) = chain.pop() {
        inner.offset = composed(&inner.offset, &next.scale, &next.offset);
        inner.scale = composed(&inner.scale, &next.scale, &[]);
    }
    let offset = composed(&inner.offset, &scale, &offset);
    let scale = composed(&inner.scale, &scale, &[]);
    let cells = |values: Vec<f64>| -> Vec<Cell> { values.into_iter().map(|value| Cell::real(rounded(value))).collect() };
    Some((gone, vec![value, cells(scale), cells(offset)]))
}

/// 成分ごとの `value * scale + offset`。足すものが無ければ積だけ。
///
/// # 契約
/// - 後: 成分ごとの積と和 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[f64], &[f64], &[f64]) -> Vec<f64>)]
fn composed(value: &[f64], scale: &[f64], offset: &[f64]) -> Vec<f64> {
    let mut made = Vec::new();
    for ((&value, &scale), lane) in value.iter().zip(scale.iter().cycle()).zip(0..) {
        let part = value * scale;
        made.push(match offset.get(lane).or_else(|| offset.first()) {
            Some(&offset) => part + offset,
            None => part,
        });
    }
    made
}

/// 一番近い `f32`。
///
/// # 契約
/// - 後: 一番近い `f32` @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(f64) -> f32)]
#[expect(clippy::cast_possible_truncation, clippy::as_conversions, reason = "`f64` から一番近い `f32` への丸めそのもの")]
fn rounded(value: f64) -> f32 {
    value as f32
}

/// 命令 `at` のほかに `target` へ書くのが、写しだけか。
///
/// # 契約
/// - 後: ほかの書き手が写しだけなら真 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], usize, &Target) -> bool)]
fn alone(own: &[Step], at: usize, target: &Target) -> bool {
    own.iter().enumerate().all(|(other, step)| {
        let Step::Do(made) = step else { return true };
        other == at || made.op == Op::MOV || !made.outs.iter().flatten().any(|out| &out.target == target)
    })
}

/// 定数の掛け算と足し算の連なりを、1 つの `mad` にする。
///
/// # 契約
/// - 後: 出力へ書く 3 成分以下の式は、1 つの `mad` になる @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn gather(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some((gone, sources)) = gathered(own, at, &uses) else { continue };
            if let Some(Step::Do(outer)) = own.get_mut(at) {
                outer.op = Op::MAD;
                outer.sources = sources;
            }
            for from in gone {
                if let Some(Step::Do(made)) = own.get_mut(from) {
                    made.outs = [None, None];
                }
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}
