//! 面の中の範囲と、面の種類。

use super::*;

/// 消す・描く・蓄える画素の範囲 (面の中だけ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// 左の列。
    pub left: u32,
    /// 右の列の次。
    pub right: u32,
    /// 下の行。
    pub bottom: u32,
    /// 上の行の次。
    pub top: u32,
}

impl Bounds {
    /// 画素が無いか。
    ///
    /// # 契約
    /// - 後: 幅か高さが 0 なら真 @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.left >= self.right || self.bottom >= self.top
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 後: 四つの辺の内側なら真 @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub const fn contains(self, Point { x, y }: Point<u32>) -> bool {
        self.left <= x && x < self.right && self.bottom <= y && y < self.top
    }

    /// 範囲 `area` との重なり。
    ///
    /// # 契約
    /// - 後: 両方の中の画素だけ @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub fn within(self, area: Area) -> Bounds {
        let end = |start: i32, size: u32| if start < 0 { size.saturating_sub(start.unsigned_abs()) } else { size.saturating_add(start.unsigned_abs()) };
        let start = |start: i32| start.max(0).cast_unsigned();
        Bounds {
            left: self.left.max(start(area.x)),
            right: self.right.min(end(area.x, area.width)),
            bottom: self.bottom.max(start(area.y)),
            top: self.top.min(end(area.y, area.height)),
        }
    }
}

/// 色の面のどれか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Plane {
    /// 見えている面。
    Front,
    /// 裏の面。
    Back,
}
