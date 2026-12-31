//! 帯の当たり判定 (Windows 実機 guest/rebarshow.golden・rebarshow6.golden の edges)。
//!
//! - 帯の行は上の端から下の端まで (下の端を含む)。行の始めの帯の左の端はクライアントの左の端で、右の端は帯の右の端を含む。
//! - 帯の左の端まではつまみの所 (RBHT_CAPTION)、その右は中 (RBHT_CLIENT)。どの帯にも入らない点は RBHT_NOWHERE で、帯の番号は -1。

use sake_geom::Point;

use super::Placed;

/// RBHT_NOWHERE・RBHT_CAPTION・RBHT_CLIENT。
const NOWHERE: u32 = 1;
const CAPTION: u32 = 2;
const CLIENT: u32 = 3;

/// 当たった所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// 帯の番号。帯の外は -1。
    pub item: u32,
    /// RBHT の値。
    pub code: u32,
}

/// 置いた帯 `placed` の、クライアントの点 `at` の当たり。
///
/// # 契約
/// - 後: 点を含む始めの帯の番号とつまみか中。無ければ帯の外 @test(a_hit_names_a_band_that_holds_the_point) @test(sake::guests rebarshow::the_default_host_matches_windows) @test(sake::guests rebarshow6::the_default_host_matches_windows)
#[must_use]
pub fn hit(placed: &[Placed], at: Point<i32>) -> Hit {
    let mut row = None;
    for (index, one) in (0_u32..).zip(placed) {
        let first = row != Some(one.row);
        row = Some(one.row);
        let left = if first { 0 } else { one.band.left };
        if (one.band.top..=one.band.bottom).contains(&at.y) && (left..=one.band.right).contains(&at.x) {
            return Hit { item: index, code: if at.x <= one.band.left { CAPTION } else { CLIENT } };
        }
    }
    Hit { item: u32::MAX, code: NOWHERE }
}
