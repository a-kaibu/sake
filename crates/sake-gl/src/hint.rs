//! glAddSwapHintRectWIN の知らせ: 次の入れ替えで写す四角 (guest/wglext.golden で測った)。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 知らせた四角。左下の角 (窓の左下から数える) と、大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct HintRect {
    /// 左。
    #[save(1)]
    pub x: i32,
    /// 下。
    #[save(2)]
    pub y: i32,
    /// 幅。
    #[save(3)]
    pub width: i32,
    /// 高さ。
    #[save(4)]
    pub height: i32,
}

/// 窓の中の四角: 列の範囲と、下から数えた行の範囲。どちらも空でない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Covered {
    /// 列。
    pub(crate) columns: core::ops::Range<u32>,
    /// 行。
    pub(crate) rows: core::ops::Range<u32>,
}

/// `start` から `length` の所を、0 から `limit` までに切る。残りが無ければ `None`。
fn clipped(start: i32, length: i32, limit: u32) -> Option<core::ops::Range<u32>> {
    let first = u32::try_from(i64::from(start).max(0)).ok()?;
    let end = u32::try_from(i64::from(start).saturating_add(i64::from(length)).clamp(0, i64::from(limit))).ok()?;
    (first < end).then_some(first..end)
}

impl HintRect {
    /// 幅 `width`・高さ `height` の窓の中の部分。
    ///
    /// # 契約
    /// - 後: 窓に掛かる部分。大きさが 0 以下か、窓の外だけなら `None` @test(a_hint_covers_its_part_of_the_window)
    #[must_use]
    pub(crate) fn covered(self, (width, height): (u32, u32)) -> Option<Covered> {
        Some(Covered { columns: clipped(self.x, self.width, width)?, rows: clipped(self.y, self.height, height)? })
    }
}
