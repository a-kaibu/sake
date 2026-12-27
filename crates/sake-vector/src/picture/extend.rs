//! ビットマップの外の位置の画素の取り方 (D2D1_EXTEND_MODE)。

use sake_num::Clamped as _;
use sake_save::Save;

/// 範囲の外の塗り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Extend {
    /// 端の画素を続ける。
    Clamp,
    /// 同じ並びを繰り返す。
    Wrap,
    /// 一つおきに裏返して繰り返す。
    Mirror,
}

impl Extend {
    /// D2D1_EXTEND_MODE の番号の塗り方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号なら `None`
    /// - 後: 0 は端、1 は繰り返し、2 は裏返し @test(sake_vector::picture::extend::tests::numbers_name_the_modes)
    #[must_use]
    pub const fn of(number: u32) -> Option<Extend> {
        match number {
            0 => Some(Extend::Clamp),
            1 => Some(Extend::Wrap),
            2 => Some(Extend::Mirror),
            _ => None,
        }
    }

    /// 長さ `size` の並びの、位置 `at` が取る画素の番号。
    ///
    /// # 契約
    /// - 後: `size` が 0 でなければ `size` より小さい番号 @test(sake_vector::picture::extend::tests::indexes_follow_an_unrolled_row)
    #[must_use]
    pub fn index(self, at: i32, size: u32) -> u32 {
        let (at, size) = (i64::from(at), i64::from(size.max(1)));
        let held = match self {
            Extend::Clamp => at.clamp(0, size.saturating_sub(1)),
            Extend::Wrap => at.rem_euclid(size),
            Extend::Mirror => {
                let turn = size.saturating_mul(2);
                let place = at.rem_euclid(turn);
                if place < size { place } else { turn.saturating_sub(1).saturating_sub(place) }
            }
        };
        u32::clamped(held)
    }
}

#[cfg(test)]
mod tests;
