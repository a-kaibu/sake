//! IWICPalette。
//!
//! 全て Windows 実機 (guest/wicpalette.golden) で測った。失敗した初期化は前の中身を残し、最後のエラーはどの方法も変えない。

use sake_windowscodecs_core::object::releasing;
use sake_image::{Census, Conversion, Format, Palette};
use sake_windowscodecs_core::palette as calls;

mod supplying;

use sake_windowscodecs_core::palette::sampling;
use super::Windowscodecs;
use super::converter::{refusal, source_palette};
use super::objects::{Halt, Object, releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::refusal::Refusal;
use super::source;
use sake::win::api::api;
use sake::win::step::Guest;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IWICPalette。並びは wincodec.h の宣言の順。
pub static IWICPALETTE: Interface = Interface {
    module: sake::win::api::Dll::Windowscodecs,
    name: "IWICPalette",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializePredefined", pure(palettes) calls::initialize_predefined)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeCustom", pure(palettes) calls::initialize_custom)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeFromBitmap", step(counting) sampling::InitializeFromBitmap)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeFromPalette", pure(palettes) calls::initialize_from_palette)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetType", pure(palettes) calls::get_type)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetColorCount", pure(palettes) calls::get_color_count)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetColors", pure(palettes) calls::get_colors)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::IsBlackWhite", pure(palettes) calls::is_black_white)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::IsGrayscale", pure(palettes) calls::is_grayscale)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::HasAlpha", pure(palettes) calls::has_alpha)),
    ],
};

/// パレットの方法の借りる状態。
fn palettes<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { palettes: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Palettes for Windowscodecs {
    fn palette(&self, at: u32) -> Option<&Palette> {
        if let Some(Object::Palette(palette)) = self.objects.kind_ref(at) { Some(palette) } else { None }
    }

    fn palette_mut(&mut self, at: u32) -> Option<&mut Palette> {
        if let Some(Object::Palette(palette)) = self.objects.kind_mut(at) { Some(palette) } else { None }
    }
}

/// 絵の色から `count` 色までのパレットを選ぶ。`transparent` なら透明な黒を含める。
///
/// # 契約
/// - 拒む: 索引の絵がパレットを持たなければ PALETTEUNAVAILABLE
/// - 後: 絵の全ての画素を一度読んで選んだパレット @test(sake::guests wicoptimal::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, usize, bool) -> Result<Palette, Halt>)]
pub(super) fn sampled(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, bitmap: u32, count: usize, transparent: bool) -> Result<Palette, Halt> {
    let facts = source::facts(ctx, api, bitmap)?;
    let colors = source_palette(ctx, api, bitmap, facts.format)?;
    let rows = source::rows(ctx, api, bitmap, facts.size.full())?;
    picked(facts.format, colors.as_ref(), facts.size.width, &rows.bytes, count, transparent)
}

/// 形式 `format` で幅 `width` の行を詰めた画素 `rows` の色から、`count` 色までのパレットを選ぶ。
///
/// # 契約
/// - 拒む: 変えられない色は [`refusal`] の答え
/// - 後: 全ての行を一度読んで選んだパレット @test(sake::guests wicoptimal::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn picked(format: Format, colors: Option<&Palette>, width: u32, rows: &[u8], count: usize, transparent: bool) -> Result<Palette, Halt> {
    let conversion = Conversion::new(format, colors, Format::Bgra32, None).map_err(refusal)?;
    let mut line = vec![0; source::row_len(Format::Bgra32, width)?];
    let mut census = Census::default();
    for row in rows.chunks(source::row_len(format, width)?.max(1)) {
        conversion.row(width, row, &mut line);
        census.count_row(&line);
    }
    Ok(census.palette(count, transparent).ok_or(Refusal::InvalidArgument)?)
}
