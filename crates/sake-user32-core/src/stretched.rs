//! DrawIcon の、システムのアイコンの大きさ (32x32) への引き伸ばし (Windows 実機 guest/drawicon.golden の small: 16x16 は
//! 縦横 2 倍になる)。

use sake_geom::Point;

#[cfg(test)]
mod tests;

/// DrawIcon の描く幅と高さ (SM_CXICON・SM_CYICON)。
pub const DRAWN: u32 = 32;

/// 描く 32x32 の画素 `at` に写る、幅と高さ `side` のアイコンの画素。
///
/// # 契約
/// - 拒む: 16 と 32 の他の大きさ (引き伸ばし方を測っていない) は `None`
/// - 後: 32 は同じ画素、16 は半分の位置 @test(tests::a_small_icon_is_doubled)
#[must_use]
pub const fn source(at: Point<u32>, side: u32) -> Option<Point<u32>> {
    let shift = match side {
        DRAWN => 0,
        16 => 1,
        _ => return None,
    };
    Some(Point { x: at.x >> shift, y: at.y >> shift })
}
