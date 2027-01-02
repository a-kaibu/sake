//! 明示の階層 (UAX #9 の X1〜X9 のうち、Windows の DirectWrite が使う、分離 (isolate) の無い古い形)。

use sake_num::{Absent, OrAbsent as _};

use super::classes::Class;

/// 埋め込みの深さの限り。
const DEEPEST: u8 = 61;

/// 一つの単位の、明示の階層と、上書きの後の分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    /// 元の分類。
    pub class: Class,
    /// 上書きの後の分類。
    pub kind: Class,
    /// 明示の階層。
    pub level: u8,
}

/// 階層 `level` の向き。
#[must_use]
pub const fn direction(level: u8) -> Class {
    if level & 1 == 0 { Class::L } else { Class::R }
}

/// 段落の階層 `paragraph` の文章の、単位ごとの明示の階層と分類。
///
/// # 契約
/// - 後: 単位の数は分類の数と同じで、階層は段落の階層以上、[`DEEPEST`] 以下 @test(tests::levels_stay_between_the_paragraph_and_the_limit) @test(sake::guests dwbdi::the_default_host_matches_windows)
#[must_use]
pub fn levels(classes: &[Class], paragraph: u8) -> Vec<Unit> {
    let mut level = paragraph;
    let mut overriding = None;
    let mut stack = Vec::new();
    let mut overflow = 0_u32;
    classes
        .iter()
        .map(|&class| {
            let mut unit = Unit { class, kind: class, level };
            match class {
                Class::Lre | Class::Rle | Class::Lro | Class::Rlo => {
                    let next = if matches!(class, Class::Rle | Class::Rlo) { level.saturating_add(1) | 1 } else { level.saturating_add(2) & !1 };
                    if next <= DEEPEST && overflow == 0 {
                        stack.push((level, overriding));
                        level = next;
                        overriding = (class == Class::Lro).then_some(Class::L).or_else(|| (class == Class::Rlo).then_some(Class::R));
                    } else {
                        overflow = overflow.saturating_add(1);
                    }
                    unit.level = level;
                }
                Class::Pdf => {
                    if overflow > 0 {
                        overflow = overflow.saturating_sub(1);
                    } else if let Some((before, kind)) = stack.pop() {
                        level = before;
                        overriding = kind;
                    }
                }
                Class::B => {
                    level = paragraph;
                    overriding = None;
                    stack.clear();
                    overflow = 0;
                    unit.level = paragraph;
                }
                Class::S => {
                    unit.level = paragraph;
                    unit.kind = overriding.absent(Absent::Omitted, class);
                }
                Class::Bn => {}
                Class::L | Class::R | Class::Al | Class::En | Class::Es | Class::Et | Class::An | Class::Cs | Class::Nsm | Class::Ws | Class::On => {
                    unit.kind = overriding.absent(Absent::Omitted, class);
                }
            }
            unit
        })
        .collect()
}

#[cfg(test)]
mod tests;
