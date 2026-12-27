//! 項目を足し引きした後の、選びの起点 ([`super`])。

/// 位置 `at` に項目を足した後の、選びの起点。
///
/// # 契約
/// - 後: 起点以前に足せば一つ後ろ @test(the_mark_follows_its_item)
#[must_use]
pub const fn mark_inserted(mark: Option<u32>, at: u32) -> Option<u32> {
    match mark {
        Some(held) if at <= held => held.checked_add(1),
        other => other,
    }
}

/// 消した項目の位置と、残った項目の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removed {
    /// 消した位置。
    pub at: u32,
    /// 残った数。
    pub left: u32,
}

/// 項目を消した後の、選びの起点。
///
/// # 契約
/// - 後: 起点より前を消せば一つ前、他は同じ位置。残った項目の終わりを越えれば終わりの項目、項目が無ければ起点は無い @test(the_mark_follows_its_item)
#[must_use]
pub fn mark_deleted(mark: Option<u32>, removed: Removed) -> Option<u32> {
    let held = mark?;
    let moved = if removed.at < held { held.checked_sub(1)? } else { held };
    removed.left.checked_sub(1).map(|last| moved.min(last))
}
