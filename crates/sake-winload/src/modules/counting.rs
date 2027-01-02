//! 読み込んだ数の数え方。

use sake_save::Save;

/// 見つけたモジュールの読み込んだ数の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Counting {
    /// 一つ増やす。
    Added,
    /// プロセスの終わりまで放さない (GET_MODULE_HANDLE_EX_FLAG_PIN)。
    Pinned,
    /// 変えない (GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)。
    Unchanged,
}

/// 数え方 `counting` の後の (読み込んだ数, 放しても外れないか)。
///
/// # 契約
/// - 拒む: 数があふれれば `None`
/// - 後: [`Counting::Added`] は外れない DLL の他の数を一つ増やし、[`Counting::Pinned`] は外れない印を付け、[`Counting::Unchanged`] は何も変えない @kani(plug_counts)
pub(super) const fn counted(loads: u32, pinned: bool, counting: Counting) -> Option<(u32, bool)> {
    match (counting, pinned) {
        (Counting::Unchanged, _) | (Counting::Added, true) => Some((loads, pinned)),
        (Counting::Pinned, _) => Some((loads, true)),
        (Counting::Added, false) => match loads.checked_add(1) {
            Some(loads) => Some((loads, false)),
            None => None,
        },
    }
}
