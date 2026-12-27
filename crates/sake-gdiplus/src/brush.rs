//! GDI+ の塗りの筆 (GpBrush) の 10 個の関数。
//!
//! Windows は筆の種類を確かめず、一色の筆にも網かけの関数が (逆も) 答える。その値も実機 (guest/gdipbrush.golden) で測り、
//! 筆の欄 ([`Brush`]) として持つ。グラデーションの筆 ([`line`]・[`path_gradient`]) と絵の筆 ([`texture`]) との取り違えは、筆の外を読み書きするので止める。どの関数も最後のエラーを変えない。

pub(super) mod blend;
mod kind;
pub(super) mod line;
pub(super) mod path_gradient;
pub(super) mod texture;
mod turning;
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Color, EnumNumber, GpBrush};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use crate::image::{leave_image, share_image};
use crate::objects;
use crate::status::{Answer, Status};

use self::line::Line;
use self::path_gradient::PathGradient;
use self::texture::Texture;

mod calls;

use calls::{create_solid_fill, create_hatch_brush, clone_brush, delete_brush, set_solid_fill_color, get_brush_type, get_solid_fill_color, get_hatch_style, get_hatch_foreground_color, get_hatch_background_color};

/// 筆の関数。
pub static APIS: [Api; 10] = [
    api!(Gdiplus, "GdipCloneBrush", clone_brush),
    api!(Gdiplus, "GdipCreateHatchBrush", create_hatch_brush),
    api!(Gdiplus, "GdipCreateSolidFill", create_solid_fill),
    api!(Gdiplus, "GdipDeleteBrush", delete_brush),
    api!(Gdiplus, "GdipGetBrushType", get_brush_type),
    api!(Gdiplus, "GdipGetHatchBackgroundColor", get_hatch_background_color),
    api!(Gdiplus, "GdipGetHatchForegroundColor", get_hatch_foreground_color),
    api!(Gdiplus, "GdipGetHatchStyle", get_hatch_style),
    api!(Gdiplus, "GdipGetSolidFillColor", get_solid_fill_color),
    api!(Gdiplus, "GdipSetSolidFillColor", set_solid_fill_color),
];

/// 網かけの形の番号の最大 (HatchStyleMax)。
const LAST_STYLE: u32 = 52;
/// 網かけの筆の、作ったときの色の欄。
const HATCH_COLOR: u32 = 1;
/// 一色の筆が網かけの関数に答える値。
const NO_HATCH: Hatch = Hatch { style: 0, fore: 0xff00_0000, back: 0xff00_0000 };

/// 塗りの筆。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Brush {
    /// 一色 (BrushTypeSolidColor)。
    #[save(1)]
    Solid {
        /// 色 (ARGB)。
        #[save(1)]
        color: u32,
    },
    /// 網かけ (BrushTypeHatchFill)。
    #[save(2)]
    Hatch {
        /// GdipSetSolidFillColor が替える欄。網かけの色には使わない。
        #[save(1)]
        color: u32,
        /// 網かけ。
        #[save(2)]
        hatch: Hatch,
    },
    /// 線のグラデーション (BrushTypeLinearGradient)。
    #[save(3)]
    Line(#[save(1)] Line),
    /// 道のグラデーション (BrushTypePathGradient)。
    #[save(4)]
    PathGradient(#[save(1)] PathGradient),
    /// 絵 (BrushTypeTextureFill)。
    #[save(5)]
    Texture(#[save(1)] Texture),
}

/// 網かけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Hatch {
    /// 形の番号 (`GpHatchStyle`)。
    #[save(1)]
    pub(super) style: u32,
    /// 線の色 (ARGB)。
    #[save(2)]
    pub(super) fore: u32,
    /// 地の色 (ARGB)。
    #[save(3)]
    pub(super) back: u32,
}

impl Hatch {
    /// 形の番号 `style` と色の網かけ。
    ///
    /// # 契約
    /// - 拒む: 番号が 0 から 52 でなければ `None` @kani(gdiplus_hatch_styles)
    /// - 後: 番号と色をそのまま持つ
    const fn of(style: u32, fore: u32, back: u32) -> Option<Hatch> {
        if style <= LAST_STYLE { Some(Hatch { style, fore, back }) } else { None }
    }
}

impl Brush {
    /// 種類の番号 (`GpBrushType`)。
    ///
    /// # 契約
    /// - 後: 一色は 0、網かけは 1、絵は 2、道のグラデーションは 3、線のグラデーションは 4 @test(sake::guests gdipbrush::the_default_host_matches_windows) @test(sake::guests gdippgrad::the_default_host_matches_windows) @test(sake::guests gdipline::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> u32{v: v <= 4})]
    const fn kind(&self) -> u32 {
        match self {
            Brush::Solid { .. } => 0,
            Brush::Hatch { .. } => 1,
            Brush::Texture(_) => 2,
            Brush::PathGradient(_) => 3,
            Brush::Line(_) => 4,
        }
    }

    /// 網かけの関数に答える値。
    ///
    /// # 契約
    /// - 拒む: グラデーションと絵の筆なら `None`
    /// - 後: 網かけの筆はその網かけ、一色の筆は形 0 と不透明な黒 @test(sake::guests gdipbrush::the_default_host_matches_windows)
    const fn hatch(&self) -> Option<Hatch> {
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
    const fn color(&self) -> Option<u32> {
        match self {
            Brush::Solid { color } | Brush::Hatch { color, .. } => Some(*color),
            Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_) => None,
        }
    }

    /// GdipCloneBrush が作る筆。
    ///
    /// # 契約
    /// - 後: 同じ筆。網かけの筆だけは、色の欄が作ったときの 1 に戻る @test(sake::guests gdipbrush::the_default_host_matches_windows) @test(sake::guests gdipline::the_default_host_matches_windows)
    fn copied(self) -> Brush {
        match self {
            Brush::Solid { .. } | Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_) => self,
            Brush::Hatch { hatch, .. } => Brush::Hatch { color: HATCH_COLOR, hatch },
        }
    }
}

