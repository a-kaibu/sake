//! 描き方の設定を替える関数。

use crate::Gdiplus;
use crate::status::Status;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::Coord;
use sake::win::args::EnumNumber;
use sake::win::args::GpGraphics;
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::page::Page;
use sake_gdiplus_rules::page::Unit;
use sake_vector::real::Real;
use super::Graphics;
use super::adjust;

impl Graphics {
    /// 補間の仕方を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_interpolation(&mut self, value: u32) -> Result<(), Status> {
        self.interpolation = match value {
            0 | 1 => 3,
            2 => 7,
            3..=7 => value,
            8.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 縁の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_smoothing(&mut self, value: u32) -> Result<(), Status> {
        self.smoothing = match value {
            0 | 1 => 3,
            2 => 4,
            3..=5 => value,
            6.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 文字の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_hint(&mut self, value: u32) -> Result<(), Status> {
        if value > 5 {
            return Err(Status::InvalidParameter);
        }
        self.hint = value;
        Ok(())
    }

    /// 文字の濃さの強め方を替える。
    ///
    /// # 契約
    /// - 拒む: 12 より大きければ InvalidParameter
    /// - 後: その値を持つ @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_contrast(&mut self, value: u32) -> Result<(), Status> {
        if value > 12 {
            return Err(Status::InvalidParameter);
        }
        self.contrast = value;
        Ok(())
    }

    /// 長さの単位を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号の単位を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    fn set_unit(&mut self, value: u32) -> Result<(), Status> {
        self.page.unit = Unit::of(value).ok_or(Status::InvalidParameter)?;
        Ok(())
    }

    /// 倍率を替える。
    ///
    /// # 契約
    /// - 拒む: [`Page::accepts`] の拒む倍率なら InvalidParameter
    /// - 後: その倍率を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Real) -> Result<(), Status>)]
    const fn set_scale(&mut self, value: Real) -> Result<(), Status> {
        if !Page::accepts(value) {
            return Err(Status::InvalidParameter);
        }
        self.page.scale = value;
        Ok(())
    }
}

/// `GdipSetCompositingMode(描く先, 合成の仕方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。合成の仕方は、どの番号も持って Ok @test(sake::guests gdipmode::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_compositing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetCompositingMode", graphics.0, |held| {
        held.mode = value.0;
        Ok(())
    })
}

/// `GdipSetCompositingQuality(描く先, 色の混ぜ方の質)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。色の混ぜ方の質は、どの番号も持って Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_compositing_quality(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetCompositingQuality", graphics.0, |held| {
        held.quality = value.0;
        Ok(())
    })
}

/// `GdipSetInterpolationMode(描く先, 補間の仕方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。補間の仕方は、0 と 1 は 3 (Bilinear)、2 は 7 (HighQualityBicubic) に直し、7 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_interpolation_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetInterpolationMode", graphics.0, |held| held.set_interpolation(value.0))
}

/// `GdipSetPageScale(描く先, 倍率)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。倍率は、[`Page::accepts`] の拒む倍率なら InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real)) -> Result<Reply, End>)]
pub(super) fn set_page_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, Real)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetPageScale", graphics.0, |held| held.set_scale(value))
}

/// `GdipSetPageUnit(描く先, 長さの単位)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。長さの単位は、1 から 6 の他は InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_page_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetPageUnit", graphics.0, |held| held.set_unit(value.0))
}

/// `GdipSetRenderingOrigin(描く先, x, y)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は網かけと誤差の散らしの原点を替えて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Coord, Coord)) -> Result<Reply, End>)]
pub(super) fn set_rendering_origin(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y): (GpGraphics, Coord, Coord)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetRenderingOrigin", graphics.0, |held| {
        held.origin = [x.0, y.0].map(i32::cast_unsigned);
        Ok(())
    })
}

/// `GdipSetSmoothingMode(描く先, 縁の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。縁の滑らかさは、0 と 1 は 3 (None)、2 は 4 (AntiAlias8x4) に直し、5 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_smoothing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetSmoothingMode", graphics.0, |held| held.set_smoothing(value.0))
}

/// `GdipSetTextContrast(描く先, 文字の濃さの強め方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。文字の濃さの強め方は、12 より大きければ InvalidParameter で変えない @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
pub(super) fn set_text_contrast(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetTextContrast", graphics.0, |held| held.set_contrast(value.0))
}

/// `GdipSetTextRenderingHint(描く先, 文字の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。文字の滑らかさは、5 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_text_rendering_hint(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetTextRenderingHint", graphics.0, |held| held.set_hint(value.0))
}
