//! DS_CENTER の無いダイアログの置き場 (Windows 実機 guest/dlgplace.golden)。
//!
//! 雛形の位置 (ダイアログの単位) は、持ち主のクライアントの左上から測る。持ち主が無いか DS_ABSALIGN なら画面の左上から。
//! 置いた箱が作業の領域を出るときは中へ戻し、下は 4 画素を残す。

use sake_geom::{Point, Rect, Size};

#[cfg(test)]
mod tests;

/// 作業の領域の下に残す画素。
const BOTTOM_GAP: i64 = 4;

/// 置くダイアログ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// 位置を測り始める画面の点。
    pub origin: Point<i32>,
    /// 雛形の位置 (ダイアログの単位)。
    pub units: Point<i32>,
    /// ダイアログの単位の基準 (書体の字の幅と高さ)。
    pub base: Size<i32>,
    /// 窓の外側の大きさ。
    pub outer: Size<i32>,
    /// 作業の領域。
    pub work: Rect<i32>,
}

impl Placing {
    /// 窓の左上。箱が下の 4 画素を残して作業の領域に入らなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 幅が作業の領域より大きいか、高さが作業の領域より 4 引いた値より大きければ `None`
    /// - 後: 雛形の位置を画素にして `origin` に足し (割り算は半分を足して 0 へ切り捨て)、作業の領域の中へ戻す @test(a_dialog_stays_inside_the_work_area) @test(the_windows_record_is_placed)
    ///
    /// 篩型で絞らない: 値はどれでも (64 ビットで計算する)
    #[must_use]
    pub fn corner(&self) -> Option<Point<i32>> {
        let x = along(self.origin.x, scaled(self.units.x, self.base.width, 4), self.work.left, i64::from(self.work.right), self.outer.width)?;
        let y = along(self.origin.y, scaled(self.units.y, self.base.height, 8), self.work.top, i64::from(self.work.bottom).saturating_sub(BOTTOM_GAP), self.outer.height)?;
        Some(Point { x, y })
    }
}

/// `value` × `base` ÷ `parts` (割る前に `parts` の半分を足し、0 へ向けて切り捨てる)。
fn scaled(value: i32, base: i32, parts: i64) -> i64 {
    let sum = i64::from(value).saturating_mul(i64::from(base)).saturating_add(parts / 2);
    match sum.checked_div(parts) {
        Some(quotient) => quotient,
        None => 0,
    }
}

/// 一つの向きの左上: `origin` + `offset` を `low` から `high` - `size` に収める。
fn along(origin: i32, offset: i64, low: i32, high: i64, size: i32) -> Option<i32> {
    let last = high.saturating_sub(i64::from(size));
    let low = i64::from(low);
    if last < low {
        return None;
    }
    let at = i64::from(origin).saturating_add(offset).min(last).max(low);
    match i32::try_from(at) {
        Ok(at) => Some(at),
        Err(core::num::TryFromIntError { .. }) => None,
    }
}
