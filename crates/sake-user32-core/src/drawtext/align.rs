//! 見出しの行の揃え方。

use sake_raster::gdi::region::Area;

use super::CAPTION;

/// 行の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// DT_LEFT。
    Left,
    /// DT_CENTER。
    Center,
    /// DT_RIGHT。
    Right,
}

impl Align {
    /// 旗 `flags` の揃え方。
    ///
    /// # 契約
    /// - 拒む: 測った三つの他の旗は `None`
    /// - 後: DT_VCENTER | DT_EXPANDTABS の他のビットが 0 なら左、1 なら中央、2 なら右 @kani(user_caption_align)
    #[must_use]
    pub const fn of(flags: u32) -> Option<Align> {
        match flags ^ CAPTION {
            0 => Some(Align::Left),
            1 => Some(Align::Center),
            2 => Some(Align::Right),
            _ => None,
        }
    }

    /// 長方形 `room` の中の、幅 `width` の行の始まり。
    ///
    /// # 契約
    /// - 後: 左は左端、右は右端から幅を引いた所、中央は残りの幅の半分 (負でも小さい方へ丸める) だけ左端から右 @kani(user_caption_start)
    #[must_use]
    pub const fn start(self, room: Area, width: i64) -> i64 {
        let spare = room.right.saturating_sub(room.left).saturating_sub(width);
        match self {
            Align::Left => room.left,
            Align::Center => room.left.saturating_add(spare >> 1),
            Align::Right => room.left.saturating_add(spare),
        }
    }
}
