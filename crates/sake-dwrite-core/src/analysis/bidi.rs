//! 双方向の階層 (DWrite の AnalyzeBidi)。
//!
//! Windows の DirectWrite は UAX #9 のうち分離 (isolate) の無い古い形 (深さは 61 まで) に、括弧の組の独自の規則を足したもの
//! (docs/measured/dwrite.md)。明示の階層 ([`explicit`])、段落をタブと段落の区切りの前でも分けた同じ階層の並びごとの弱い型 ([`weak`])、
//! 段落全体の括弧の組 ([`brackets`])、中立の型と暗黙の階層の順に決める。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use self::classes::{Class, class_of};
use self::explicit::{Unit, direction};
use crate::units::character;

pub mod brackets;
pub mod classes;
pub mod explicit;
pub mod operation;
pub mod weak;

/// 単位の、明示の階層と解決した階層。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Levels {
    /// 明示の階層。
    pub explicit: u8,
    /// 解決した階層。
    pub resolved: u8,
}

/// 規則の分かっていない文章。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// 埋め込みの符号と、括弧かタブの両方がある。
    CodesWithBrackets,
    /// 開き括弧が多く重なる。
    DeepBrackets,
}

/// UTF-16 の単位ごとの分類。代用の組の二つの単位は、その字の分類。
fn unit_classes(units: &[u16]) -> Vec<Class> {
    let mut classes = Vec::with_capacity(units.len());
    let mut rest = units;
    while let Some((point, width)) = character(rest) {
        rest = rest.get(width..).absent(Absent::PastEnd, &[]);
        classes.extend(core::iter::repeat_n(class_of(point), width));
    }
    classes
}

/// 一つの段落の、同じ階層の並び (単位の位置)。タブと段落の区切りの前で分ける。
fn runs(units: &[Unit]) -> Vec<Vec<usize>> {
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<&Unit> = None;
    for (at, unit) in units.iter().enumerate().filter(|(_, unit)| !unit.class.is_removed()) {
        let joins = last.is_some_and(|last| last.level == unit.level && !matches!(unit.class, Class::S | Class::B));
        match runs.last_mut() {
            Some(run) if joins => run.push(at),
            Some(_) | None => runs.push(vec![at]),
        }
        last = Some(unit);
    }
    runs
}

/// 並び `run` の初めと終わりの向き (sor と eor)。
fn bounds(units: &[Unit], runs: &[Vec<usize>], index: usize, paragraph: u8) -> (Class, Class) {
    let level_of = |run: Option<&Vec<usize>>| run.and_then(|run| run.first()).and_then(|at| units.get(*at)).map(|unit| unit.level).absent(Absent::PastEnd, paragraph);
    let own = level_of(runs.get(index));
    let before = index.checked_sub(1).map(|before| level_of(runs.get(before))).absent(Absent::PastEnd, paragraph);
    let after = level_of(runs.get(index.saturating_add(1)));
    let separated = runs.get(index).and_then(|run| run.first()).and_then(|at| units.get(*at)).is_some_and(|unit| matches!(unit.class, Class::S | Class::B));
    let start = if separated { own } else { before.max(own) };
    (direction(start), direction(after.max(own)))
}

/// 中立の型の並び (N1 と N2) に向きを与える。`ends` は並びの初めと終わりの向き。
fn neutrals(kinds: &mut [Class], ends: (Class, Class), embedding: Class) {
    let strong = |kind: Class| {
        if kind == Class::L {
            Some(Class::L)
        } else {
            matches!(kind, Class::R | Class::En | Class::An).then_some(Class::R)
        }
    };
    let mut before = ends.0;
    let mut rest = kinds;
    while let Some(&first) = rest.first() {
        if let Some(own) = strong(first) {
            before = own;
            rest = rest.get_mut(1..).absent(Absent::PastEnd, &mut []);
            continue;
        }
        let run = rest.iter().take_while(|kind| strong(**kind).is_none()).count();
        let Some((run, after)) = rest.split_at_mut_checked(run) else { return };
        let next = after.first().and_then(|kind| strong(*kind)).absent(Absent::PastEnd, ends.1);
        run.fill(if before == next { before } else { embedding });
        rest = after;
    }
}

/// 暗黙の階層 (I1 と I2)。
const fn implicit(level: u8, kind: Class) -> u8 {
    let raise = match (level & 1, kind) {
        (0, Class::R) | (1, Class::L | Class::En | Class::An) => 1,
        (0, Class::En | Class::An) => 2,
        _ => 0,
    };
    level.saturating_add(raise)
}

/// 段落の階層 `paragraph` の文章の、単位ごとの階層。段落の区切りまでを一つずつ決める (区切りは前の段落に付き、何も引き継がない)。
///
/// # 契約
/// - 拒む: 埋め込みの符号と括弧かタブの両方がある段落と、開き括弧が [`brackets::DEEPEST`] を超えて重なる段落
/// - 後: 単位の数は文章と同じで、解決した階層は段落の階層以上 @test(tests::every_unit_gets_levels) @test(sake::guests dwbdi::the_default_host_matches_windows)
///
/// # Errors
/// [`Unknown`]。
pub fn levels(text: &[u16], paragraph: u8) -> Result<Vec<Levels>, Unknown> {
    let classes = unit_classes(text);
    let mut found = Vec::with_capacity(text.len());
    let mut rest = text;
    for classes in classes.split_inclusive(|class| *class == Class::B) {
        let (own, after) = rest.split_at_checked(classes.len()).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        found.extend(one_paragraph(own, classes, paragraph)?);
    }
    Ok(found)
}

/// 一つの段落 `text` (分類 `classes`) の階層。
fn one_paragraph(text: &[u16], classes: &[Class], paragraph: u8) -> Result<Vec<Levels>, Unknown> {
    let bracketed = text.iter().any(|unit| classes::bracket_of(u32::from(*unit)).is_some());
    if classes.iter().any(|class| class.is_code()) && (bracketed || classes.contains(&Class::S)) {
        return Err(Unknown::CodesWithBrackets);
    }
    let units = explicit::levels(classes, paragraph);
    let runs = runs(&units);
    let mut kinds: Vec<Class> = units.iter().map(|unit| unit.kind).collect();
    for (index, run) in runs.iter().enumerate() {
        let mut own: Vec<Class> = run.iter().filter_map(|at| kinds.get(*at).copied()).collect();
        weak::resolve(&mut own, bounds(&units, &runs, index, paragraph).0);
        for (at, kind) in run.iter().zip(own) {
            if let Some(slot) = kinds.get_mut(*at) {
                *slot = kind;
            }
        }
    }
    if bracketed {
        // 括弧のある文章は符号が無いので、無いものとして扱う単位を除いた全体が一つの段落の階層。
        let kept: Vec<usize> = runs.iter().flatten().copied().collect();
        let units_kept: Vec<u16> = kept.iter().filter_map(|at| text.get(*at).copied()).collect();
        let classes_kept: Vec<Class> = kept.iter().filter_map(|at| classes.get(*at).copied()).collect();
        let mut kinds_kept: Vec<Class> = kept.iter().filter_map(|at| kinds.get(*at).copied()).collect();
        brackets::resolve(&units_kept, &classes_kept, &mut kinds_kept, direction(paragraph)).map_err(|brackets::TooDeep| Unknown::DeepBrackets)?;
        for (at, kind) in kept.iter().zip(kinds_kept) {
            if let Some(slot) = kinds.get_mut(*at) {
                *slot = kind;
            }
        }
    }
    let mut resolved: Vec<Option<u8>> = vec![None; units.len()];
    for (index, run) in runs.iter().enumerate() {
        let level = run.first().and_then(|at| units.get(*at)).map(|unit| unit.level).absent(Absent::PastEnd, paragraph);
        let mut own: Vec<Class> = run.iter().filter_map(|at| kinds.get(*at).copied()).collect();
        neutrals(&mut own, bounds(&units, &runs, index, paragraph), direction(level));
        for (at, kind) in run.iter().zip(own) {
            if let Some(slot) = resolved.get_mut(*at) {
                *slot = Some(implicit(level, kind));
            }
        }
    }
    // タブは段落の階層。無いものとして扱う単位は、前の単位の階層。
    let mut last = paragraph;
    Ok(units
        .iter()
        .zip(resolved)
        .map(|(unit, resolved)| {
            last = if unit.class == Class::S { paragraph } else { resolved.absent(Absent::Omitted, last) };
            Levels { explicit: unit.level, resolved: last }
        })
        .collect())
}

#[cfg(test)]
mod tests;
