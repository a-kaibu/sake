//! 括弧の組の向き (UAX #9 の N0 にあたる Windows の規則。guest/dwbdi.golden と総当たりの測定に一致する)。
//!
//! - 組は段落の中で内側から対にする (括弧の正規の等価は見ない)。タブを挟む組は段落の向き。
//! - 中に段落の向きの強い字がある組を先に、他の組を後に、それぞれ開く順に決める。数字は強い字に数えず、アラビアの数字は R に数える。
//! - 中に段落の向きの字があれば段落の向き。逆の向きだけなら、前か後の最も近い強い字がその向きならその向き、他は段落の向き。
//! - 中に強い字が無ければ、前と後の最も近い強い字が同じならその向き、他は段落の向き。前後を探すのはタブまで。

use super::classes::{Class, bracket_of};

/// 対にできる開き括弧の数の限り (UAX #9 の BD16)。
pub const DEEPEST: usize = 63;

/// 強い字の向き。
const fn strength(kind: Class) -> Option<Class> {
    if matches!(kind, Class::L) {
        Some(Class::L)
    } else if matches!(kind, Class::R | Class::An) {
        Some(Class::R)
    } else {
        None
    }
}

/// 開き括弧が [`DEEPEST`] を超えて重なった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooDeep;

/// 段落の単位 `units` (字と、その型) の括弧の組の位置。
fn pairs(units: &[u16], kinds: &[Class]) -> Result<Vec<(usize, usize)>, TooDeep> {
    let mut open: Vec<(u32, usize)> = Vec::new();
    let mut found = Vec::new();
    for (at, (&unit, &kind)) in units.iter().zip(kinds).enumerate() {
        let point = u32::from(unit);
        match bracket_of(point) {
            Some((other, true)) if kind == Class::On => {
                if open.len() >= DEEPEST {
                    return Err(TooDeep);
                }
                open.push((other, at));
            }
            Some((_, false)) if kind == Class::On => {
                if let Some(depth) = open.iter().rposition(|(closing, _)| *closing == point) {
                    found.extend(open.get(depth).map(|(_, from)| (*from, at)));
                    open.truncate(depth);
                }
            }
            Some(_) | None => {}
        }
    }
    found.sort_unstable();
    Ok(found)
}

/// `found` の順に見て、タブまでの最も近い強い字。無ければ `end`。
fn nearest<'a>(found: impl Iterator<Item = (&'a Class, &'a Class)>, end: Class) -> Class {
    for (&kind, &class) in found {
        if let Some(strong) = strength(kind) {
            return strong;
        }
        if class == Class::S {
            break;
        }
    }
    end
}

/// 段落の向き `embedding` の文章の、弱い型を決めた後の型 `kinds` の括弧の組に向きを書く。
///
/// # 契約
/// - 拒む: 開き括弧が [`DEEPEST`] を超えて重なる文章
/// - 後: 括弧でない単位の型は変えない @test(tests::only_brackets_change) @test(sake::guests dwbdi::the_default_host_matches_windows)
///
/// # Errors
/// [`TooDeep`]。
pub fn resolve(units: &[u16], classes: &[Class], kinds: &mut [Class], embedding: Class) -> Result<(), TooDeep> {
    let opposite = if embedding == Class::L { Class::R } else { Class::L };
    let (tabbed, mut others): (Vec<_>, Vec<_>) = pairs(units, kinds)?.into_iter().partition(|&(from, to)| classes.get(from..to).is_some_and(|between| between.contains(&Class::S)));
    let set = |kinds: &mut [Class], (from, to): (usize, usize), direction: Class| {
        for at in [from, to] {
            if let Some(kind) = kinds.get_mut(at) {
                *kind = direction;
            }
        }
    };
    for pair in tabbed {
        set(kinds, pair, embedding);
    }
    let inside = |kinds: &[Class], (from, to): (usize, usize), direction: Class| kinds.get(from.saturating_add(1)..to).is_some_and(|between| between.iter().any(|kind| strength(*kind) == Some(direction)));
    others.sort_by_key(|&pair| (!inside(kinds, pair, embedding), pair.0));
    for pair in others {
        let (from, to) = pair;
        let before = nearest(kinds.iter().zip(classes).take(from).rev(), embedding);
        let after = nearest(kinds.iter().zip(classes).skip(to.saturating_add(1)), embedding);
        let direction = if inside(kinds, pair, embedding) {
            embedding
        } else if inside(kinds, pair, opposite) {
            if before == opposite || after == opposite { opposite } else { embedding }
        } else if before == after {
            before
        } else {
            embedding
        };
        set(kinds, pair, direction);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
