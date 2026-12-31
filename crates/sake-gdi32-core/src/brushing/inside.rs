//! 図形の中の塗り: 模様と、透明の背景が網かけの線の間を残すか。
//!
//! 図形と領域の塗りはこの型だけを受け取るので、背景の描き方を見ずに塗れない。`PatBlt` と `FillRect` は
//! 透明の背景でも線の間を塗るので [`pattern`] をそのまま使う (guest/hatchmode.golden)。

use sake_raster::geom::Point;
use sake_winapi::step::Halt;

use super::{Laid, Pattern, pattern};
use crate::canvas::{Canvas, Target};
use crate::surface::Area;
use crate::tile::Reading;
use crate::tools::Brush;

/// `SetBkMode` の TRANSPARENT。
const TRANSPARENT: u32 = 1;

/// 図形の中を塗る模様。
pub struct Inside {
    pattern: Pattern,
    see_through: bool,
}

/// 塗る矩形に合わせた [`Inside`]。
pub struct LaidInside<'a> {
    laid: Laid<'a>,
    see_through: bool,
}

impl Inside {
    /// DC の背景の描き方に従う、ブラシの塗り。中空のブラシなら `None`。
    ///
    /// # Errors
    ///
    /// [`pattern`] の誤り。
    pub fn of(canvas: &dyn Canvas, brush: Brush, target: &Target) -> Result<Option<Self>, Halt> {
        let see_through = target.dc.attributes.mode() == TRANSPARENT;
        Ok(pattern(canvas, brush, target)?.map(|pattern| Self { pattern, see_through }))
    }

    /// ペンの色 `color` で隙間なく塗る。
    #[must_use]
    pub const fn pen(color: u32) -> Self {
        Self { pattern: Pattern::Solid(color), see_through: false }
    }

    /// 矩形 `part` に合わせた模様。
    ///
    /// # Errors
    ///
    /// [`Pattern::laid`] の誤り。
    pub fn laid(&self, part: Area, reading: Reading) -> Result<LaidInside<'_>, Halt> {
        Ok(LaidInside { laid: self.pattern.laid(part, reading)?, see_through: self.see_through })
    }
}

impl LaidInside<'_> {
    /// 装置の座標 `spot` に塗る模様の値。残す画素なら `None`。
    ///
    /// # 契約
    /// - 後: 透明の背景の網かけの線の間だけが `None` @test(sake::guests hatchmode::the_default_host_matches_windows)
    #[must_use]
    pub fn value(&self, spot: Point<u32>) -> Option<u32> {
        (!(self.see_through && self.laid.gap(spot))).then(|| self.laid.at(spot))
    }
}
