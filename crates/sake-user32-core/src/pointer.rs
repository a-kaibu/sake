//! マウスの動きの合計と座標の計算。合計を覚える装置は `sake-user32` の `input::pointer`。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 動きの合計 (32 ビットで回る)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Travel {
    /// 右への動き。
    pub x: i32,
    /// 下への動き。
    pub y: i32,
    /// ホイールの前への回転 (一刻みが 120)。
    pub wheel: i32,
}

/// ある時点のマウスの動きの合計。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Moves {
    /// 全ての動き (dinput.dll の装置が読む)。
    pub all: Travel,
    /// SendInput の絶対の位置の移動を除いた動き (dinput8.dll の装置が読む)。
    pub device: Travel,
}

impl Travel {
    /// `before` からこの合計までの動き。
    ///
    /// # 契約
    /// - 後: 軸ごとの差 (32 ビットで回る) @kani(user_pointer_travel)
    #[must_use]
    pub const fn since(self, before: Travel) -> Travel {
        Travel { x: self.x.wrapping_sub(before.x), y: self.y.wrapping_sub(before.y), wheel: self.wheel.wrapping_sub(before.wheel) }
    }

    /// この合計に `more` を足したもの。
    ///
    /// # 契約
    /// - 後: 軸ごとの和 (32 ビットで回る) @kani(user_pointer_travel)
    #[must_use]
    pub const fn and(self, more: Travel) -> Travel {
        Travel { x: self.x.wrapping_add(more.x), y: self.y.wrapping_add(more.y), wheel: self.wheel.wrapping_add(more.wheel) }
    }
}

/// SPI_GETMOUSE の既定の一つ目の境目: 越えた動きをポインタの加速が倍にする。
const DOUBLED_ABOVE: u32 = 6;

/// dinput.dll の装置が読む、`moved` 画素の動き (加速が倍にした動きを元に戻す)。
///
/// # 契約
/// - 拒む: 無し
/// - 後: 大きさが 6 までの動きはそのまま、越えれば半分 (0 へ切り捨てる) @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_unaccelerated)
#[must_use]
pub const fn unaccelerated(moved: i32) -> i32 {
    if moved.unsigned_abs() > DOUBLED_ABOVE { moved / 2 } else { moved }
}

/// 画面の一辺の画素の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenLength(pub i32);

/// MOUSEEVENTF_ABSOLUTE の 0 から 65535 の座標 `at` の、長さ `extent` ([`ScreenLength`]) の画面の画素 (実機は小数を切り捨てる)。
///
/// # 契約
/// - 拒む: 0 から 65535 でない座標なら `None`
/// - 後: 画面を 65536 に分けた座標のある画素 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_absolute_pixel)
#[must_use]
pub fn absolute_pixel(at: i32, ScreenLength(extent): ScreenLength) -> Option<i32> {
    match at {
        0..=0xFFFF => i32::try_from(i64::from(at).wrapping_mul(i64::from(extent)) >> 16).ok(),
        _ => None,
    }
}
