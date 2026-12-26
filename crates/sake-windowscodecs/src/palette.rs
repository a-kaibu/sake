//! IWICPalette。
//!
//! 全て Windows 実機 (guest/wicpalette.golden) で測った。失敗した初期化は前の中身を残し、最後のエラーはどの方法も変えない。

use sake_image::{Census, Conversion, Format, Palette, Predefined};

use super::Windowscodecs;
use super::foreign;
use super::transform::guest_source;
use super::converter::{refusal, source_palette};
use super::loads::{self, inked};
use super::objects::{Halt, add_ref, given, palette_at, query_interface, read, release, set_palette_at, settled, write};
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use super::source;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::api;
use sake::win::args::{Bool32, ComObject, DataLength, EnumNumber};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IWICPalette。並びは wincodec.h の宣言の順。
pub static IWICPALETTE: Interface = Interface {
    module: sake::win::api::Dll::Windowscodecs,
    name: "IWICPalette",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializePredefined", initialize_predefined)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeCustom", initialize_custom)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeFromBitmap", initialize_from_bitmap)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::InitializeFromPalette", initialize_from_palette)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetType", get_type)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetColorCount", get_color_count)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::GetColors", get_colors)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::IsBlackWhite", is_black_white)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::IsGrayscale", is_grayscale)),
        Slot::Api(api!(Windowscodecs, "IWICPalette::HasAlpha", has_alpha)),
    ],
};

/// WICBitmapPaletteType の決まったパレット。
///
/// # 契約
/// - 拒む: 決まったパレットの番号 (2〜12) でなければ `None`
/// - 後: 番号のパレット。[`number_of`] で元に戻る @kani(wic_palette_types_round_trip) @test(sake::guests wicpalette::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (拒む)
pub(super) const fn predefined_of(number: u32) -> Option<Predefined> {
    match number {
        2 => Some(Predefined::BlackWhite),
        3 => Some(Predefined::Halftone8),
        4 => Some(Predefined::Halftone27),
        5 => Some(Predefined::Halftone64),
        6 => Some(Predefined::Halftone125),
        7 => Some(Predefined::Halftone216),
        8 => Some(Predefined::Halftone252),
        9 => Some(Predefined::Halftone256),
        10 => Some(Predefined::Gray4),
        11 => Some(Predefined::Gray16),
        12 => Some(Predefined::Gray256),
        _ => None,
    }
}

/// パレットの WICBitmapPaletteType。
///
/// # 契約
/// - 後: 決まったパレットなら 2〜12、色を渡したパレットは 0 (WICBitmapPaletteTypeCustom) @kani(wic_palette_types_round_trip) @test(sake::guests wicpalette::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
const fn number_of(kind: Option<Predefined>) -> u32 {
    match kind {
        None => 0,
        Some(Predefined::BlackWhite) => 2,
        Some(Predefined::Halftone8) => 3,
        Some(Predefined::Halftone27) => 4,
        Some(Predefined::Halftone64) => 5,
        Some(Predefined::Halftone125) => 6,
        Some(Predefined::Halftone216) => 7,
        Some(Predefined::Halftone252) => 8,
        Some(Predefined::Halftone256) => 9,
        Some(Predefined::Gray4) => 10,
        Some(Predefined::Gray16) => 11,
        Some(Predefined::Gray256) => 12,
    }
}

/// IWICPalette::InitializePredefined。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`
/// - 後: 決まったパレットの番号でなければ E_INVALIDARG。他は中身をそのパレットにして S_OK (0 でない `transparent` なら透明な色を足す) @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りる。パレットの中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, EnumNumber, Bool32)) -> Result<Reply, End>)]
fn initialize_predefined(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, number, transparent): (ComObject, EnumNumber, Bool32)) -> Result<Reply, End> {
    settled(match predefined_of(number.0) {
        None => Err(Refusal::InvalidArgument.into()),
        Some(kind) => set_palette_at(ctx, "IWICPalette::InitializePredefined", this.0, Palette::predefined(kind, transparent.0 != 0)),
    })
}

/// IWICPalette::InitializeCustom。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。色を読めなければ access violation
/// - 後: 257 色以上と、色があるのに NULL の並びは E_INVALIDARG。他は中身を渡した色にして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りる。パレットの中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
fn initialize_custom(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, colors, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    settled(customized(ctx, this.0, colors, count.0))
}

/// [`initialize_custom`] の中身。
///
/// # 契約
/// - 拒む: [`initialize_custom`] の拒むもの
/// - 後: パレットの中身は渡した色 @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りる。パレットの中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, u32) -> Result<(), Halt>)]
fn customized(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, colors: Va, count: u32) -> Result<(), Halt> {
    if count > 256 || (count > 0 && colors.get() == 0) {
        return Err(Refusal::InvalidArgument.into());
    }
    let mut held = Vec::new();
    let mut at = colors.get();
    for _ in 0..count {
        held.push(read::<u32>(ctx, Va::new(at))?);
        at = at.wrapping_add(4);
    }
    set_palette_at(ctx, "IWICPalette::InitializeCustom", this, Palette::custom(held).ok_or(Refusal::InvalidArgument)?)
}

/// 絵の色から `count` 色までのパレットを選ぶ。`transparent` なら透明な黒を含める。
///
/// # 契約
/// - 拒む: 索引の絵がパレットを持たなければ PALETTEUNAVAILABLE
/// - 後: 絵の全ての画素を一度読んで選んだパレット @test(sake::guests wicoptimal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を読む途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (拒む)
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
///
/// 篩型で絞らない: 画素はどの値でも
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

/// IWICPalette::InitializeFromBitmap。
///
/// # 契約
/// - 拒む: パレットでない物と、絵の源でない物なら `End`
/// - 後: 源の NULL と、2〜256 でない色の数は E_INVALIDARG。絵の拒みは [`sampled`] で、パレットの中身は前のまま。他はパレットの中身を絵の色から選んで S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicoptimal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, Bool32)) -> Result<Reply, End>)]
fn initialize_from_bitmap(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, bitmap, count, transparent): (ComObject, Va, DataLength, Bool32)) -> Result<Reply, End> {
    const API: &str = "IWICPalette::InitializeFromBitmap";
    if bitmap.get() == 0 || !(2..=256).contains(&count.0) {
        return Ok(Reply::Return(code(Refusal::InvalidArgument)));
    }
    if guest_source(ctx, bitmap.get()) {
        let start = foreign::sample::Start { this: this.0, source: bitmap.get(), count: count.0, transparent: transparent.0 != 0, converting: None };
        return match palette_at(ctx, API, this.0).and_then(|_| foreign::sample::start(ctx, start)) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    let count = host_len(count.0);
    settled(palette_at(ctx, API, this.0).and_then(|_| source::outside(ctx, API, bitmap.get())).and_then(|_| {
        if source::facts(ctx, API, bitmap.get())?.format == Format::Cmyk32 {
            inked(ctx)?;
        }
        let palette = sampled(ctx, API, bitmap.get(), count, transparent.0 != 0)?;
        loads::bitmap(ctx)?;
        set_palette_at(ctx, API, this.0, palette)
    }))
}

/// IWICPalette::InitializeFromPalette。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`
/// - 後: NULL は E_INVALIDARG。他は中身を渡したパレットの写しにして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りる。パレットの中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject)) -> Result<Reply, End>)]
fn initialize_from_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, from): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IWICPalette::InitializeFromPalette";
    settled(palette_at(ctx, API, from.0).and_then(|palette| set_palette_at(ctx, API, this.0, palette)))
}

/// パレットから求めた語を出力先へ書く。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG、書けなければ access violation、パレットでない物なら `End`
/// - 後: 出力先に `of` の答え @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, fn(&Palette) -> u32) -> Result<Reply, End>)]
fn told(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, out: Va, of: fn(&Palette) -> u32) -> Result<Reply, End> {
    settled(given(out).and_then(|()| palette_at(ctx, api, this)).and_then(|palette| write(ctx, out, &of(&palette).to_le_bytes())))
}

/// IWICPalette::GetType。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は WICBitmapPaletteType を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_type(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IWICPalette::GetType", this.0, out, |palette| number_of(palette.kind()))
}

/// IWICPalette::GetColorCount。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は色の数を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_color_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IWICPalette::GetColorCount", this.0, out, Palette::count)
}

/// IWICPalette::GetColors。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: 並びか数の出力先の NULL は E_INVALIDARG。他は `count` 色までを書き、書いた数を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_colors(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, count, colors, actual): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    settled(given(colors).and(given(actual)).and_then(|()| palette_at(ctx, "IWICPalette::GetColors", this.0)).and_then(|palette| {
        let mut bytes = Vec::new();
        let mut written = 0_u32;
        for (color, _) in palette.colors().iter().zip(0..count.0) {
            bytes.extend_from_slice(&color.to_le_bytes());
            written = written.saturating_add(1);
        }
        write(ctx, colors, &bytes)?;
        write(ctx, actual, &written.to_le_bytes())
    }))
}

/// IWICPalette::IsBlackWhite。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は黒と白の 2 色だけかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn is_black_white(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IWICPalette::IsBlackWhite", this.0, out, |palette| u32::from(palette.is_black_white()))
}

/// IWICPalette::IsGrayscale。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は不透明な灰色だけかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn is_grayscale(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IWICPalette::IsGrayscale", this.0, out, |palette| u32::from(palette.is_gray()))
}

/// IWICPalette::HasAlpha。
///
/// # 契約
/// - 拒む: パレットでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は不透明でない色があるかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn has_alpha(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IWICPalette::HasAlpha", this.0, out, |palette| u32::from(palette.has_alpha()))
}

#[cfg(kani)]
mod proofs;
