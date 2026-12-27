//! 表示リストの名前の範囲。

use super::*;

/// 続いた名前。両端を含む。
type Span = (u32, u32);

/// `first` から `count` 個の、32 ビットで回る名前の続き。
///
/// # 契約
/// - 後: 回らなければ一つ、回れば二つの続きで、合わせて `count` 個 @kani(gl_list_spans)
pub(super) const fn spans(first: u32, count: u32) -> [Option<Span>; 2] {
    let Some(more) = count.checked_sub(1) else { return [None, None] };
    match first.checked_add(more) {
        Some(last) => [Some((first, last)), None],
        None => [Some((first, u32::MAX)), Some((0, first.wrapping_add(more)))],
    }
}

/// 続き `held` から続き `gone` を除いた、前と後の残り。
///
/// # 契約
/// - 後: `held` の中で `gone` の外の名前だけ @kani(gl_list_rest)
pub(super) const fn rest((start, end): Span, (from, to): Span) -> [Option<Span>; 2] {
    if end < from || to < start {
        return [Some((start, end)), None];
    }
    let before = if start < from { Some((start, from.saturating_sub(1))) } else { None };
    let after = if to < end { Some((to.saturating_add(1), end)) } else { None };
    [before, after]
}

/// 続いた空のリストか、一つのリスト。
#[derive(Clone, Debug, PartialEq, Save)]
pub(super) struct Run {
    /// 最後の名前。
    #[save(1)]
    pub(super) last: u32,
    /// 呼び出し。
    #[save(2)]
    pub(super) orders: Rc<[Order]>,
}

/// `first` から `count` 個の、32 ビットで回る名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    /// 初めの名前。
    pub first: u32,
    /// 数。
    pub count: u32,
}
