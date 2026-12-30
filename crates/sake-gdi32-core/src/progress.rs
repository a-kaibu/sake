//! 進み具合の棒の部品の番号と、塗る矩形の計算。

use sake_raster::gdi::region::Area;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 描く高さ。10 から 24 の全てと 25・26・28・32・40・48 を測った (guest/progcc6.golden)。光と明るくする絵は高さ 18 の絵を伸び縮みさせる。
const HEIGHTS: core::ops::RangeInclusive<i64> = 10..=48;

/// 矩形の左と右に空ける幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    /// 左。
    pub before: i64,
    /// 右。
    pub after: i64,
}

/// 部品と状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbered {
    /// 部品の番号。
    pub part: u32,
    /// 状態の番号。
    pub state: u32,
}

/// 部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 枠と地。
    Frame,
    /// 塗り。
    Fill,
    /// 塗りの上を流れる光。
    Light,
    /// 光が流れる間、塗りの全体を明るくする絵。`share` / 255 に薄める。
    Pulse {
        /// 絵の全体に掛ける不透明度。
        share: u8,
    },
}

impl Part {
    /// 部品 `part` の状態 `state`。
    ///
    /// # 契約
    /// - 拒む: 測っていない部品と状態は `None`
    /// - 後: 状態 1 の部品 1 は枠、5 は塗り、7 は薄めない明るくする絵、8 は光 @kani(gdi_progress_parts) @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Numbered) -> Option<Part>)]
    pub const fn numbered(Numbered { part, state }: Numbered) -> Option<Part> {
        match (part, state) {
            (1, 1) => Some(Part::Frame),
            (5, 1) => Some(Part::Fill),
            (7, 1) => Some(Part::Pulse { share: u8::MAX }),
            (8, 1) => Some(Part::Light),
            _ => None,
        }
    }
}

/// 幅 `width` の塗りの、左と右に空ける幅。
///
/// # 契約
/// - 後: 幅 24 までは空けず、25 は右に、26 からは左右に 1 ずつ空ける @kani(gdi_progress_margins) @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(i64) -> Margins)]
pub const fn margins(width: i64) -> Margins {
    match width {
        i64::MIN..=24 => Margins { before: 0, after: 0 },
        25 => Margins { before: 0, after: 1 },
        26..=i64::MAX => Margins { before: 1, after: 1 },
    }
}

/// 描ける矩形の幅。
///
/// # 契約
/// - 拒む: 高さが測った範囲に無い矩形と、幅の無い矩形は `None` @test(only_measured_heights_have_a_width)
#[must_use]
pub fn bar_width(area: Area) -> Option<i64> {
    let width = area.right.checked_sub(area.left).filter(|width| *width > 0)?;
    HEIGHTS.contains(&area.bottom.checked_sub(area.top)?).then_some(width)
}

/// 矩形の上下を 1 ずつと、左右を `margins` だけ空けた中。
///
/// # 契約
/// - 後: 四つの辺を内へ寄せる @test(the_inside_is_within_the_area)
#[must_use]
pub const fn inside(area: Area, Margins { before, after }: Margins) -> Area {
    Area { left: area.left.saturating_add(before), top: area.top.saturating_add(1), right: area.right.saturating_sub(after), bottom: area.bottom.saturating_sub(1) }
}
