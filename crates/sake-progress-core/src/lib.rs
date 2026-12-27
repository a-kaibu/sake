//! 進み具合の数え方と、報告の組み立て。
//!
//! 読むのは呼ぶ側 (sake-progress)。ここは読んだ文字列と名前の並びを数えるだけで、ホストにも sake の状態にも触れない。

pub mod api;
pub mod debt;
pub mod history;
pub mod html;
pub mod lines;
pub mod page;

/// 百分率 (切り捨て)。分母が 0 なら `None`。
#[must_use]
pub const fn percent(part: usize, whole: usize) -> Option<usize> {
    part.saturating_mul(100).checked_div(whole)
}

#[cfg(test)]
mod tests;
