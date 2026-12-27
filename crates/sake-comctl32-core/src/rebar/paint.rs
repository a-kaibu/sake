//! ReBarWindow32 の地の絵 (Windows 実機 guest/rebarpaint.golden・rebarpaint6.golden)。WM_ERASEBKGND が描き、WM_PAINT は何も描かない。
//!
//! - クライアントを塗る (版 5.82 は面の色、版 6 は白)。
//! - 行ごとに、行の下に暗い線と明るい線を 1 行ずつ引く。版 6 は最後の行の下の端の行も薄い線にする。
//! - 同じ行の帯の間は、左の帯の右の端 (版 6 は 2 右) に暗い線と明るい線を 1 列ずつ、行の上から暗い線の行まで引く。

use sake_geom::{Rect, Size};

use super::Placed;

/// 版 6 の帯の間の線の、左の帯の右の端からの位置。
const THEMED_LINE: i32 = 2;

/// 絵の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// 版 5.82 の地 (COLOR_BTNFACE)。
    Face,
    /// 版 5.82 の暗い線 (COLOR_BTNSHADOW)。
    Shadow,
    /// 版 5.82 の明るい線 (COLOR_BTNHIGHLIGHT)。
    Highlight,
    /// 版 6 の地。
    Paper,
    /// 版 6 の最後の行の薄い線。
    Faint,
    /// 版 6 の暗い線。
    Dark,
    /// 版 6 の明るい線。
    Light,
}

/// 塗るもの一つ (座標は帯のクライアント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    /// 矩形。
    pub rect: Rect<i32>,
    /// 色。
    pub shade: Shade,
}

/// 置いた帯 `placed` を持つ、クライアントの大きさ `client` の帯の地 (`version6` は版 6)。
///
/// # 契約
/// - 拒む: 帯が無ければ `None` (測っていない)
/// - 後: 地、行ごとの線、帯の間の線の順。横は帯の幅を越えない @test(sake::guests rebarpaint::the_default_host_matches_windows) @test(sake::guests rebarpaint6::the_default_host_matches_windows) @test(the_ground_is_painted_first) @test(the_ground_stays_inside)
#[must_use]
pub fn erase(placed: &[Placed], client: Size<i32>, version6: bool) -> Option<Vec<Fill>> {
    let last = placed.last()?.row;
    let (ground, dark, light) = if version6 { (Shade::Paper, Shade::Dark, Shade::Light) } else { (Shade::Face, Shade::Shadow, Shade::Highlight) };
    let whole = Rect { left: 0, top: 0, right: client.width, bottom: client.height };
    let mut out = vec![Fill { rect: whole, shade: ground }];
    let across = |top: i32, shade: Shade| Fill { rect: Rect { left: 0, top, right: client.width, bottom: top.saturating_add(1) }, shade };
    for (at, one) in placed.iter().enumerate() {
        let follows = placed.get(at.saturating_add(1)).filter(|next| next.row == one.row);
        // 行の線は、行の最後の帯のところで一度だけ引く。
        if follows.is_none() {
            out.push(across(one.band.bottom, dark));
            out.push(across(one.band.bottom.saturating_add(1), light));
            if version6 && one.row == last {
                out.push(across(one.band.bottom.saturating_sub(1), Shade::Faint));
            }
        }
    }
    for (at, one) in placed.iter().enumerate() {
        if placed.get(at.saturating_add(1)).is_some_and(|next| next.row == one.row) {
            let column = |left: i32, shade: Shade| {
                let rect = Rect { left, top: one.band.top, right: left.saturating_add(1), bottom: one.band.bottom.saturating_add(1) };
                Fill { rect, shade }
            };
            let at = one.band.right.saturating_add(if version6 { THEMED_LINE } else { 0 });
            out.push(column(at, dark));
            out.push(column(at.saturating_add(1), light));
        }
    }
    Some(out)
}
