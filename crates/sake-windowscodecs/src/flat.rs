//! 工場を通さずに呼ぶ関数: 画素の形式の変換、工場の作り手、共有メモリの上のビットマップ。
//!
//! 全て Windows 実機 (guest/wicflat.golden・guest/wicsection.golden) で測った。

use sake_image::{Format, Size};

use super::Windowscodecs;
use super::bitmap::{Bitmap, Held, Pixels};
use super::converter::{self, Converter};
use super::factory::format_at;
use super::needs;
use super::objects::{Halt, Object, drop_reference, given, hand_out, made, settled, write};
use super::hresult::{code, of_windows};
use sake_windowscodecs_core::lock::Locks;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{AccessMask, ComObject, DataLength, Offset, Revision, Span};
use sake::win::handles::Handle;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Windowscodecs, "WICConvertBitmapSource", convert_bitmap_source),
    api!(Windowscodecs, "WICCreateBitmapFromSection", create_bitmap_from_section),
    api!(Windowscodecs, "WICCreateBitmapFromSectionEx", create_bitmap_from_section_ex),
    api!(Windowscodecs, "WICCreateImagingFactory_Proxy", create_imaging_factory),
];

/// 工場の版 (WINCODEC_SDK_VERSION1・WINCODEC_SDK_VERSION2)。
const VERSIONS: [u32; 2] = [0x236, 0x237];
/// 96 dpi の横と縦の解像度 (double の小さい桁の語から)。
const SCREEN: [u32; 4] = [0, 0x4058_0000, 0, 0x4058_0000];
/// 見え方を置ける位置の刻み。
const GRANULARITY: u32 = 0x1_0000;
/// 共有メモリのビットマップの、受け取るアクセス (WICSectionAccessLevelRead)。
const SECTION_READ: u32 = 1;

/// WICConvertBitmapSource。
///
/// # 契約
/// - 拒む: WIC の物でない源と、扱わない変換なら `End`。形式を読めないか書けなければ access violation
/// - 後: WICCreateImagingFactory_Proxy が工場を作った後なら、いつも最後のエラーを 0 にする。源の NULL は E_INVALIDARG。他は、同じ形式でも新しい変換器を参照 1 で作り、ディザ無しで初期化した答え。索引の形式へは絵の色から選んだパレットを使う。断れば出力先は触らない @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake::guests wicflaterr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変換器を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Va, ComObject, Va)) -> Result<Reply, End>)]
fn convert_bitmap_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, (format, under, out): (Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "WICConvertBitmapSource";
    if ctx.dll().greeted {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if under.0 == 0 {
        return Ok(Reply::Return(code(Refusal::InvalidArgument)));
    }
    let made = made(ctx, Object::Converter(Converter::New))?;
    let initialized = converter::initialized(ctx, API, made, under.0, format, converter::CHOSEN);
    if initialized.is_err() {
        drop_reference(ctx, API, made)?;
    }
    settled(initialized.and_then(|()| write(ctx, out, &made.to_le_bytes())))
}

/// WICCreateImagingFactory_Proxy。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、二つの版の番号でなければ WINCODEC_ERR_UNSUPPORTEDVERSION で出力先は触らない。他は参照 1 の新しい工場の IWICImagingFactory を書いて S_OK @test(sake::guests wicflat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Revision, Va)) -> Result<Reply, End>)]
fn create_imaging_factory(ctx: &mut Ctx<'_, '_, Windowscodecs>, (version, out): (Revision, Va)) -> Result<Reply, End> {
    settled(given(out).and_then(|()| {
        if !VERSIONS.contains(&version.0) {
            return Err(Refusal::UnsupportedVersion.into());
        }
        ctx.dll_mut().greeted = true;
        hand_out(ctx, Object::Factory, out)
    }))
}

/// WICCreateBitmapFromSection。
///
/// # 契約
/// - 拒む: [`sectioned`] の拒むもの
/// - 後: 読むアクセスの WICCreateBitmapFromSectionEx と同じ @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Span, Span, Va, Handle, DataLength, Offset, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_section(ctx: &mut Ctx<'_, '_, Windowscodecs>, (width, height, format, section, stride, offset, out): (Span, Span, Va, Handle, DataLength, Offset, Va)) -> Result<Reply, End> {
    settled(sectioned(ctx, "WICCreateBitmapFromSection", (width.0, height.0, format), (section.0, stride.0, offset.0), SECTION_READ, out))
}

/// WICCreateBitmapFromSectionEx。
///
/// # 契約
/// - 拒む: [`sectioned`] の拒むもの
/// - 後: [`sectioned`] の答え @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Span, Span, Va, Handle, DataLength, Offset, AccessMask, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_section_ex(ctx: &mut Ctx<'_, '_, Windowscodecs>, (width, height, format, section, stride, offset, access, out): (Span, Span, Va, Handle, DataLength, Offset, AccessMask, Va)) -> Result<Reply, End> {
    settled(sectioned(ctx, "WICCreateBitmapFromSectionEx", (width.0, height.0, format), (section.0, stride.0, offset.0), access.0, out))
}

/// 共有メモリの上のビットマップを作る。
///
/// # 契約
/// - 拒む: 形式を読めないか書けなければ access violation、見え方を作れない拒みは [`needs::map`]
/// - 後: 拒みは、出力先の NULL・INVALID_HANDLE_VALUE の共有メモリ・0 の幅か高さ、知らない形式、読むでないアクセス、[`window`] の拒み、見え方を置けない訳 (最後のエラーもその訳) の順で、出力先は触らない。他は最後のエラーを 0 にし、共有メモリの画素をそのまま読む 96 dpi のビットマップを書いて S_OK。行の幅は確かめない @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, (u32, u32, Va), (u32, u32, u32), u32, Va) -> Result<(), Halt>)]
fn sectioned(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, (width, height, format): (u32, u32, Va), (section, stride, offset): (u32, u32, u32), access: u32, out: Va) -> Result<(), Halt> {
    given(out)?;
    if section == u32::MAX || width == 0 || height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    let format: Format = format_at(ctx, api, format)?;
    if access != SECTION_READ {
        return Err(Refusal::InvalidArgument.into());
    }
    let (low, inner, len) = window(stride, height, offset)?;
    let view = match needs::map(ctx, api, section, low, len)? {
        Ok(view) => view,
        Err(error) => {
            ctx.set_last_error(error)?;
            return Err(Halt::Answer(Reply::Return(of_windows(error.number()))));
        }
    };
    ctx.set_last_error(WinError::SUCCESS)?;
    let held = Held { at: view.wrapping_add(inner), stride };
    hand_out(ctx, Object::Bitmap(Bitmap { size: Size { width, height }, format, resolution: SCREEN, palette: None, locks: Locks::Free, pixels: Pixels::Section { held, view } }), out)
}

/// 位置 `offset` から `height` 行の画素を含む見え方の、始まりの位置・その中の画素の位置・大きさ。
///
/// # 契約
/// - 拒む: 行を全て並べた大きさか、見え方の大きさが 32 ビットに収まらなければ `ValueOverflow` @kani(wic_section_windows_hold_the_rows)
/// - 後: 始まりは [`GRANULARITY`] の倍数で、始まりと中の位置の和は `offset`、大きさは中の位置と行の和 @kani(wic_section_windows_hold_the_rows) @test(sake::guests wicsection::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (拒む)
fn window(stride: u32, height: u32, offset: u32) -> Result<(u32, u32, u32), Refusal> {
    let inner = offset & GRANULARITY.wrapping_sub(1);
    let len = stride.checked_mul(height).and_then(|rows| rows.checked_add(inner)).ok_or(Refusal::ValueOverflow)?;
    Ok((offset ^ inner, inner, len))
}

#[cfg(kani)]
mod proofs;
