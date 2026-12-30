//! PathMatchSpec の照合。

/// `*`。
const STAR: u16 = 0x2A;
/// `?`。
const QUESTION: u16 = 0x3F;
/// `;`。
const SEMICOLON: u16 = 0x3B;
/// 空白。
const SPACE: u16 = 0x20;
/// `.`。
const DOT: u16 = 0x2E;
/// どの名前にも合う `*.*`。
const EVERY: [u16; 3] = [STAR, DOT, STAR];

/// 名前 `name` が、`;` で区切ったパターンの列 `spec` のどれかに合うか。`?` は一単位、`*` は零以上の単位に合う。各パターンの
/// 頭の空白は飛ばし、`*.*` はどの名前にも合う。空の `spec` はどの名前にも合う (Windows 実機)。大文字と小文字は呼ぶ側が揃える。
///
/// # 契約
/// - 後: `spec` が空か、どれか一つのパターンに合えば真 @test(the_match_agrees_with_the_definition)
#[must_use]
pub fn matches(name: &[u16], spec: &[u16]) -> bool {
    if spec.is_empty() {
        return true;
    }
    for pattern in spec.split(|&unit| unit == SEMICOLON) {
        let spaces = pattern.iter().take_while(|&&unit| unit == SPACE).count();
        let pattern: Vec<u16> = pattern.iter().copied().skip(spaces).collect();
        if pattern == EVERY || wild(name, &pattern) {
            return true;
        }
    }
    false
}

/// 一つのパターン。`reached` の `i` 番目は、名前の頭の `i` 単位がここまでのパターンに合うか。
fn wild(name: &[u16], pattern: &[u16]) -> bool {
    let mut reached: Vec<bool> = std::iter::once(true).chain(name.iter().map(|_| false)).collect();
    for &unit in pattern {
        if unit == STAR {
            let mut any = false;
            for here in &mut reached {
                any |= *here;
                *here = any;
            }
        } else {
            let mut before = false;
            let units = std::iter::once(None).chain(name.iter().copied().map(Some));
            for (here, taken) in reached.iter_mut().zip(units) {
                let next = before && taken.is_some_and(|taken| unit == QUESTION || unit == taken);
                before = *here;
                *here = next;
            }
        }
    }
    reached.last() == Some(&true)
}

pub mod calls;

#[cfg(test)]
mod tests {
    use super::{DOT, EVERY, QUESTION, SEMICOLON, SPACE, STAR, matches};
    use proptest::prelude::*;

    /// 定義どおりの照合。
    fn defined(name: &[u16], pattern: &[u16]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some((&STAR, rest)) => defined(name, rest) || name.split_first().is_some_and(|(_, tail)| defined(tail, pattern)),
            Some((&unit, rest)) => name.split_first().is_some_and(|(&first, tail)| (unit == QUESTION || unit == first) && defined(tail, rest)),
        }
    }

    fn units(of: &'static [u16]) -> impl Strategy<Value = Vec<u16>> {
        prop::collection::vec(prop::sample::select(of), 0..8)
    }

    proptest! {
        /// 区切ったパターンのどれかに定義どおり合うときに限り真。
        #[test]
        fn the_match_agrees_with_the_definition(name in units(&[0x41, 0x42, DOT, SPACE]), spec in units(&[0x41, 0x42, DOT, SPACE, STAR, QUESTION, SEMICOLON])) {
            let expected = spec.is_empty() || spec.split(|&unit| unit == SEMICOLON).any(|pattern| {
                let spaces = pattern.iter().take_while(|&&unit| unit == SPACE).count();
                let pattern: Vec<u16> = pattern.iter().copied().skip(spaces).collect();
                pattern == EVERY || defined(&name, &pattern)
            });
            prop_assert_eq!(matches(&name, &spec), expected);
        }
    }
}
