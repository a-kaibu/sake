//! 二つの項目の順序 (`IShellItem::Compare`)。

use super::names::full;
use super::{Item, S_FALSE, S_OK};

/// 比べ方 (SICHINTF)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// SICHINT_DISPLAY、SICHINT_CANONICAL、SICHINT_ALLFIELDS。
    Display,
    /// SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL。
    Path,
}

impl Hint {
    /// SICHINTF の値の比べ方。
    ///
    /// # 契約
    /// - 拒む: 測っていない値は `None`
    #[must_use]
    pub const fn of(value: u32) -> Option<Self> {
        match value {
            0 | 0x8000_0000 | 0x1000_0000 => Some(Hint::Display),
            0x2000_0000 => Some(Hint::Path),
            _ => None,
        }
    }
}

/// 道筋を大文字にした単位の列。
fn folded(item: &Item, fold: fn(u16) -> u16) -> Option<Vec<u16>> {
    let path = match item {
        Item::Node(parts) => full(parts),
        Item::Drive => full(&[]),
        Item::Computer | Item::Desktop => return None,
    };
    Some(path.into_iter().map(fold).collect())
}

/// `left` と `right` の順序: (順序 -1・0・1、HRESULT)。`fold` は名前の照合の大文字の表 (ホストの表を渡す)。
///
/// # 契約
/// - 拒む: 違う項目の道筋の順序でない比べ方と、道筋の無い項目の違うもの同士は `None`
/// - 後: 同じ項目 (大文字と小文字は区別しない) は 0 と S_OK。道筋の比べ方は逆にすると順序が反る @test(tests::the_path_order_reverses)
#[must_use]
pub fn order(left: &Item, right: &Item, hint: Hint, fold: fn(u16) -> u16) -> Option<(i32, u32)> {
    let same = left == right || folded(left, fold).is_some_and(|path| folded(right, fold).is_some_and(|other| path == other));
    if same {
        return Some((0, S_OK));
    }
    if hint != Hint::Path {
        return None;
    }
    let order = folded(left, fold)?.cmp(&folded(right, fold)?);
    Some((if order.is_lt() { -1 } else { 1 }, S_FALSE))
}
