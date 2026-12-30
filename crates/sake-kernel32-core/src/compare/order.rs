//! 二つの列の順。

use core::cmp::Ordering;

use crate::codepage::{CodePage, ansi, wide};
use crate::sortkey::{PLAIN_FLAGS, Page, Pair, Rules, compare_keys};

/// 既定のコードページの、並びのキーの組。
#[must_use]
pub const fn page(code_page: CodePage) -> Page {
    match code_page {
        CodePage::Japanese => Page::Japanese,
        CodePage::Western => Page::Western,
    }
}

const fn code_page_of(page: Page) -> CodePage {
    match page {
        Page::Japanese => CodePage::Japanese,
        Page::Western => CodePage::Western,
    }
}

pub(super) fn order_of(first: &[u8], second: &[u8], rules: Rules) -> Option<Ordering> {
    if first == second { Some(Ordering::Equal) } else { compare_keys(Pair { first, second }, rules) }
}

fn exact_ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    ansi(units, code_page).filter(|bytes| wide(bytes, code_page).as_deref() == Some(units))
}

pub(super) fn wide_order(first: &[u16], second: &[u16], rules: Rules) -> Option<Ordering> {
    if first == second {
        return Some(Ordering::Equal);
    }
    let code_page = code_page_of(rules.code_page);
    order_of(&exact_ansi(first, code_page)?, &exact_ansi(second, code_page)?, rules)
}

/// [`linguistic_order`] が順を決めない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unordered {
    /// 受け取らない旗。
    Flags,
    /// 順を測っていない字。
    Unmeasured,
}

/// 言語の並びでの順 (`CompareStringW`)。NUL の字は重みが無い。
///
/// # Errors
/// 受け取らない旗か、順を測っていない字。
///
/// # 契約
/// - 後: 同じ列は `Equal` で、引数を入れ替えると順が逆になる @test(order_is_antisymmetric)
pub fn linguistic_order(first: &[u16], second: &[u16], flags: u32, code_page: CodePage) -> Result<Ordering, Unordered> {
    let rules = Rules::linguistic(flags, page(code_page)).ok_or(Unordered::Flags)?;
    let weighted = |units: &[u16]| units.iter().copied().filter(|unit| *unit != 0).collect::<Vec<_>>();
    let (first, second) = (weighted(first), weighted(second));
    let foreign = first.iter().chain(&second).any(|unit| *unit > 0x7F);
    if first != second && foreign && flags & !PLAIN_FLAGS != 0 {
        return Err(Unordered::Unmeasured);
    }
    wide_order(&first, &second, rules).ok_or(Unordered::Unmeasured)
}
