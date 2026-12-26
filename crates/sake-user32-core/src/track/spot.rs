//! 画面の点がメニューのどこか。

use sake_geom::{Point, Rect};

use super::{Slot, Spot};
use crate::popup::Layout;

/// 開いたメニュー一つの場所。
#[derive(Clone, Copy, Debug)]
pub struct Opened<'a> {
    /// ウィンドウの左上 (画面の座標)。
    pub origin: Point<i32>,
    /// ウィンドウの中の並び。
    pub layout: &'a Layout,
}

/// 画面の点 `at` の指す所。開いたメニュー (`opened` は浅い方から) は深いものが手前で、どれもメニューの行より手前にある。
/// 区切りの上も [`Spot::Entry`] である。
#[must_use]
pub fn spot(at: Point<i32>, opened: &[Opened<'_>], bar: &[(Slot, Rect<i32>)]) -> Spot {
    for (depth, menu) in opened.iter().enumerate().rev() {
        let within = Point { x: at.x.saturating_sub(menu.origin.x), y: at.y.saturating_sub(menu.origin.y) };
        let size = menu.layout.size;
        if !(Rect { left: 0, top: 0, right: size.width, bottom: size.height }).contains(within) {
            continue;
        }
        return match menu.layout.row_at(within).map(u32::try_from) {
            Some(Ok(item)) => Spot::Entry { depth, item },
            Some(Err(std::num::TryFromIntError { .. })) | None => Spot::Border,
        };
    }
    match bar.iter().find(|(_, rect)| rect.contains(at)) {
        Some(&(slot, _)) => Spot::Bar(slot),
        None => Spot::Outside,
    }
}

#[cfg(test)]
mod tests;
