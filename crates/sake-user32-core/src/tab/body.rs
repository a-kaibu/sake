//! 見出しの行を上か下に置くタブの、見出しの位置と中身の長方形 (Windows 実機 guest/tabbottom.golden)。
//!
//! - TCS_BOTTOM の見出しは、下の端がクライアントの下の端の 2 画素上。
//! - TCM_ADJUSTRECT は、見出しの側を見出しの高さと 4 画素、他の三辺を 4 画素だけ縮める。wParam が真なら同じだけ広げる。

use super::ORIGIN;
use crate::shapes::TAB_EDGE;
use sake_geom::Rect;

/// TCS_BOTTOM。
pub const TCS_BOTTOM: u32 = 0x0002;

/// 見出しの行のある側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 上。
    Top,
    /// 下 (TCS_BOTTOM)。
    Bottom,
}

impl Side {
    /// 様式 `style` のタブの見出しの側。
    ///
    /// # 契約
    /// - 後: TCS_BOTTOM があれば下 @test(tabs_at_the_bottom_mirror_the_top) @test(sake::guests tabbottom::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(style: u32) -> Self {
        if style & TCS_BOTTOM == 0 { Self::Top } else { Self::Bottom }
    }
}

/// 上の端から並べた見出し `items` を、高さ `client` のクライアントの下の端へ移す。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 幅と高さを変えず、下の端が `client` - 2 の長方形 @test(tabs_at_the_bottom_mirror_the_top) @test(sake::guests tabbottom::the_default_host_matches_windows)
#[must_use]
pub fn lowered(items: Vec<[i32; 4]>, client: i32) -> Option<Vec<[i32; 4]>> {
    let floor = client.checked_sub(ORIGIN)?;
    items.into_iter().map(|[left, top, right, bottom]| Some([left, floor.checked_sub(bottom.checked_sub(top)?)?, right, floor])).collect()
}

/// TCM_ADJUSTRECT の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjust {
    /// タブの長方形から中身へ (wParam が偽)。
    Inner,
    /// 中身からタブの長方形へ (wParam が真)。
    Outer,
}

/// 見出しの行の高さと、行のある側と、直す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// 見出し一つの高さ (見出しが無ければ 0)。
    pub height: i32,
    /// 見出しの側。
    pub side: Side,
    /// 直す向き。
    pub adjust: Adjust,
}

/// 見出しの側を見出しの高さと 4 画素、他の三辺を 4 画素とする縁で、長方形 `rect` を直す (32 ビットで回る)。
///
/// # 契約
/// - 後: 上の長方形。内と外は互いに逆 @test(the_two_adjustments_undo_each_other) @test(sake::guests tabbottom::the_default_host_matches_windows)
#[must_use]
pub const fn adjusted(Rect { left, top, right, bottom }: Rect<i32>, Band { height, side, adjust }: Band) -> Rect<i32> {
    let strip = height.wrapping_add(TAB_EDGE);
    let (above, below) = match side {
        Side::Top => (strip, TAB_EDGE),
        Side::Bottom => (TAB_EDGE, strip),
    };
    match adjust {
        Adjust::Inner => Rect { left: left.wrapping_add(TAB_EDGE), top: top.wrapping_add(above), right: right.wrapping_sub(TAB_EDGE), bottom: bottom.wrapping_sub(below) },
        Adjust::Outer => Rect { left: left.wrapping_sub(TAB_EDGE), top: top.wrapping_sub(above), right: right.wrapping_add(TAB_EDGE), bottom: bottom.wrapping_add(below) },
    }
}
