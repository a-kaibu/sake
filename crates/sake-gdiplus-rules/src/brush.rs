//! 塗りの筆 (GpBrush) の中身。一色と網かけの筆の欄と、グラデーションと絵の筆の中身を持つ。

use crate::loaded::Resolution;
use sake_save::Save;

use crate::line::Line;
use crate::matrix::{Matrix, Order};
use sake_vector::real::Real;
use crate::path_gradient::PathGradient;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Image {
    /// 画素の番号。
    pub sheet: u32,
    /// `GdipBitmapSetResolution` で指定した解像度。無ければ画素の解像度。
    pub set: Option<Resolution>,
}

impl Image {
    /// 画素 `sheet` の、解像度を指定していない絵。
    #[must_use]
    pub const fn of(sheet: u32) -> Image {
        Image { sheet, set: None }
    }
}

/// 絵の筆。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Texture {
    /// 筆の持つ絵。
    pub image: Image,
    /// 塗り方の番号 (`GpWrapMode`)。
    pub wrap: u32,
    /// 筆から塗る面への行列。
    pub matrix: Matrix,
}

/// 筆を動かす移動の大きさの限り。
const FARTHEST: Real = Real::from_bits(0x4700_0000);

/// 網かけの形の番号の最大 (HatchStyleMax)。
const LAST_STYLE: u32 = 52;
/// 網かけの筆の、作ったときの色の欄。
pub const HATCH_COLOR: u32 = 1;
/// 一色の筆が網かけの関数に答える値。
const NO_HATCH: Hatch = Hatch { style: 0, fore: 0xff00_0000, back: 0xff00_0000 };

/// 塗りの筆。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Brush {
    /// 一色 (BrushTypeSolidColor)。
    Solid {
        /// 色 (ARGB)。
        color: u32,
    },
    /// 網かけ (BrushTypeHatchFill)。
    Hatch {
        /// GdipSetSolidFillColor が替える欄。網かけの色には使わない。
        color: u32,
        /// 網かけ。
        hatch: Hatch,
    },
    /// 線のグラデーション (BrushTypeLinearGradient)。
    Line(Line),
    /// 道のグラデーション (BrushTypePathGradient)。
    PathGradient(PathGradient),
    /// 絵 (BrushTypeTextureFill)。
    Texture(Texture),
}

/// 網かけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hatch {
    /// 形の番号 (`GpHatchStyle`)。
    pub style: u32,
    /// 線の色 (ARGB)。
    pub fore: u32,
    /// 地の色 (ARGB)。
    pub back: u32,
}

impl Hatch {
    /// 形の番号が 0 から 52 の網かけ。
    ///
    /// # 契約
    /// - 拒む: 番号が 0 から 52 でなければ `None` @kani(gdiplus_hatch_styles)
    /// - 後: 番号と色をそのまま持つ
    #[must_use]
    pub const fn checked(self) -> Option<Hatch> {
        if self.style <= LAST_STYLE { Some(self) } else { None }
    }
}

impl Brush {
    /// 種類の番号 (`GpBrushType`)。
    ///
    /// # 契約
    /// - 後: 一色は 0、網かけは 1、絵は 2、道のグラデーションは 3、線のグラデーションは 4 @test(sake::guests gdipbrush::the_default_host_matches_windows) @test(sake::guests gdippgrad::the_default_host_matches_windows) @test(sake::guests gdipline::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> u32{v: v <= 4})]
    #[must_use]
    pub const fn kind(&self) -> u32 {
        match self {
            Brush::Solid { .. } => 0,
            Brush::Hatch { .. } => 1,
            Brush::Texture(_) => 2,
            Brush::PathGradient(_) => 3,
            Brush::Line(_) => 4,
        }
    }

    /// 変換 `world` の下で塗る筆。網かけと一色は装置の画素に固定で、絵と線のグラデーションは移動の分だけ動く。
    ///
    /// # 契約
    /// - 拒む: 整数の画素の移動でない変換は `None`
    /// - 後: 移動は筆の行列の後に掛ける (guest/gdipfillx.golden) @proptest(sake_gdiplus_rules::brush::tests::a_brush_moves_only_by_whole_pixels)
    #[must_use]
    pub fn under(&self, world: &Matrix) -> Option<Brush> {
        let by = world.shift()?;
        let whole = |value: Real| value.abs().below(FARTHEST) && Real::from_int(value.to_int().cast_signed()).equals(value);
        if !(whole(by.x) && whole(by.y)) {
            return None;
        }
        let mut brush = self.clone();
        match &mut brush {
            Brush::Texture(texture) => texture.matrix = texture.matrix.translated(by.x, by.y, Order::Append),
            Brush::Line(line) => line.matrix = line.matrix.translated(by.x, by.y, Order::Append),
            Brush::Solid { .. } | Brush::Hatch { .. } | Brush::PathGradient(_) => {}
        }
        Some(brush)
    }

    /// 網かけの関数に答える値。
    ///
    /// # 契約
    /// - 拒む: グラデーションと絵の筆なら `None`
    /// - 後: 網かけの筆はその網かけ、一色の筆は形 0 と不透明な黒 @test(sake::guests gdipbrush::the_default_host_matches_windows)
    #[must_use]
    pub const fn hatch(&self) -> Option<Hatch> {
        match self {
            Brush::Solid { .. } => Some(NO_HATCH),
            Brush::Hatch { hatch, .. } => Some(*hatch),
            Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_) => None,
        }
    }

    /// 一色の筆の色の欄。
    ///
    /// # 契約
    /// - 拒む: グラデーションと絵の筆なら `None`
    /// - 後: 一色の筆はその色、網かけの筆は同じ場所の欄 @test(sake::guests gdipbrush::the_default_host_matches_windows)
    #[must_use]
    pub const fn color(&self) -> Option<u32> {
        match self {
            Brush::Solid { color } | Brush::Hatch { color, .. } => Some(*color),
            Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_) => None,
        }
    }

    /// GdipCloneBrush が作る筆。
    ///
    /// # 契約
    /// - 後: 同じ筆。網かけの筆だけは、色の欄が作ったときの 1 に戻る @test(sake::guests gdipbrush::the_default_host_matches_windows) @test(sake::guests gdipline::the_default_host_matches_windows)
    #[must_use]
    pub fn copied(self) -> Brush {
        match self {
            Brush::Solid { .. } | Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_) => self,
            Brush::Hatch { hatch, .. } => Brush::Hatch { color: HATCH_COLOR, hatch },
        }
    }
}

