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
    ///
    /// 篩型で絞らない: 番号と色はゲストの値でどの値でも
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
    ///
    /// 篩型で絞らない: 色はゲストの値でどの値でも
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

/// `value` が無ければ、他の種類の筆を渡した使い方として止める。
fn of_kind<T>(api: &'static str, value: Option<T>) -> Result<T, End> {
    value.ok_or(unsupported(api, GdiplusCase::AnotherBrush))
}

/// `GdipCreateSolidFill(色, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は色 (ARGB) をそのまま持つ一色の筆のポインタを書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Color, Va)) -> Result<Reply, End>)]
fn create_solid_fill(ctx: &mut Ctx<'_, '_, Gdiplus>, (color, out): (Color, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateSolidFill";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Brush::Solid { color: color.0 }, out),
    }
}

/// `GdipCreateHatchBrush(形, 線の色, 地の色, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か形の番号が 0 から 52 でなければ InvalidParameter で出力先に触れない。他は網かけの筆のポインタを書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (EnumNumber, Color, Color, Va)) -> Result<Reply, End>)]
fn create_hatch_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (style, fore, back, out): (EnumNumber, Color, Color, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateHatchBrush";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match Hatch::of(style.0, fore.0, back.0) {
        Some(hatch) => objects::give_object(ctx, API, Brush::Hatch { color: HATCH_COLOR, hatch }, out),
        None => Ok(Status::InvalidParameter.reply()),
    }
}

/// `GdipCloneBrush(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ新しい筆 ([`Brush::copied`]) のポインタを書いて Ok。絵の筆は、絵の画素を分け合う @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn clone_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneBrush";
    match objects::held_for_output::<Brush>(ctx, API, brush.0, out)? {
        Ok(brush) => {
            if let Brush::Texture(texture) = &brush {
                share_image(ctx, texture.image)?;
            }
            objects::give_object(ctx, API, brush.copied(), out)
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDeleteBrush(筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`leave_image`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は筆を (絵の筆なら絵も) 消して Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵のブロックを返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
fn delete_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteBrush";
    match objects::held_object::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Texture(texture)) => leave_image(ctx, texture.image)?,
        Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => {}
        Err(status) => return Ok(status.reply()),
    }
    objects::discard_object::<Brush>(ctx, API, brush.0)
}

/// `GdipSetSolidFillColor(筆, 色)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は筆の色の欄を替えて Ok。網かけの筆でも欄は変わるが、線の色と地の色は変わらない @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color)) -> Result<Reply, End>)]
fn set_solid_fill_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, color): (GpBrush, Color)) -> Result<Reply, End> {
    const API: &str = "GdipSetSolidFillColor";
    match objects::held_mut::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Solid { color: held } | Brush::Hatch { color: held, .. }) => {
            *held = color.0;
            Ok(Status::Ok.reply())
        }
        Ok(Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_)) => Err(unsupported(API, GdiplusCase::AnotherBrush)),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetBrushType(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は種類の番号 ([`Brush::kind`]) を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_brush_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetBrushType", brush.0, out, |brush: &Brush| Ok(brush.kind()))
}

/// `GdipGetSolidFillColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は筆の色の欄 (網かけの筆では、替えるまで 1)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_solid_fill_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetSolidFillColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| of_kind(API, brush.color()))
}

/// `GdipGetHatchStyle(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの形の番号 (一色の筆では 0)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_hatch_style(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchStyle";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.style))
}

/// `GdipGetHatchForegroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの線の色 (一色の筆では不透明な黒)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_hatch_foreground_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchForegroundColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.fore))
}

/// `GdipGetHatchBackgroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの地の色 (一色の筆では不透明な黒)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_hatch_background_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchBackgroundColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.back))
}
