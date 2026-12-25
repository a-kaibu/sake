//! 出力の画面の設定の一覧 (IDXGIOutput::GetDisplayModeList)。
//!
//! CI の Windows (guest/dxgimodes.golden): 画面へ出せる形なら、一覧は EnumDisplaySettingsA の 32 ビットの設定と同じ 13 の大きさが
//! 同じ順に並び、刷新の速さは 64/1、走査は順次、拡大の仕方は決めない。求める形はどれでも並びは同じで、求めた形を写す。出せない形の
//! 一覧は空で成功する。最後のエラーは変えない。

use super::object::put;
use super::{Dxgi, INVALID_CALL, MORE_DATA};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DxgiFormat, Flags};
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::gdi32::windowed::refresh::FREQUENCY;
use sake::win::user32::display::SIZES;
use sake::win::{Reply, state};

/// 尋ね方の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Listing {
    /// DXGI_ERROR_INVALID_CALL で、何も書かない。
    Invalid,
    /// 画面の設定を全て並べる。
    Full,
    /// 一覧は空。
    Empty,
}

/// 形 `format` と旗 `flags` の一覧。旗は DXGI_ENUM_MODES_INTERLACED (1)・SCALING (2)・STEREO (4)・DISABLED_STEREO (8)。
///
/// # 契約
/// - 拒む: 測っていない旗か形なら、その場合 @kani(dxgi_mode_listing)
/// - 後: STEREO だけなら `Invalid`、0 から 3 と DISABLED_STEREO なら、10 ビットずつ・16 ビットの浮動小数点・8 ビットずつの四つの色の形 (sRGB も) は `Full`、測った他の形は `Empty` @kani(dxgi_mode_listing) @test(sake::guests dxgimodes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形と旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Listing, DxgiCase>)]
pub(super) const fn listing(format: u32, flags: u32) -> Result<Listing, DxgiCase> {
    match flags {
        4 => return Ok(Listing::Invalid),
        0..=3 | 8 => {}
        _ => return Err(DxgiCase::ModeFlags),
    }
    match format {
        0x0A | 0x18 | 0x1C | 0x1D | 0x57 | 0x5B => Ok(Listing::Full),
        0 | 0x1B | 0x29 | 0x55 | 0x56 | 0x58 | 0x7FFF_FFFF => Ok(Listing::Empty),
        _ => Err(DxgiCase::ModeFormat),
    }
}

/// 一覧の設定を、形 `format` の DXGI_MODE_DESC で並べた語。
///
/// # 契約
/// - 後: 大きさごとに、幅・高さ・64・1・`format`・DXGI_MODE_SCANLINE_ORDER_PROGRESSIVE (1)・DXGI_MODE_SCALING_UNSPECIFIED (0) @test(sake::guests dxgimodes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32) -> _)]
fn descriptions(format: u32) -> impl Iterator<Item = [u32; 7]> {
    SIZES.into_iter().map(move |(width, height)| [width, height, FREQUENCY, 1, format, 1, 0])
}

/// IDXGIOutput::GetDisplayModeList。
///
/// # 契約
/// - 拒む: 面でない、[`listing`] の拒む形、読み書きできない番地なら `End`
/// - 後: STEREO か、数の置き場が NULL なら DXGI_ERROR_INVALID_CALL で何も書かない。設定の置き場が NULL なら数だけを書いて S_OK。他は数の入るだけ書き、足りなければ DXGI_ERROR_MORE_DATA、足りれば書いた数にして S_OK @test(sake::guests dxgimodes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_display_mode_list(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, flags, count, out): (ComObject, DxgiFormat, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIOutput::GetDisplayModeList";
    ctx.dll().id(API, this.0)?;
    let modes: Vec<[u32; 7]> = match listing(format.0, flags.0).map_err(|case| unsupported(API, case))? {
        Listing::Invalid => return Ok(Reply::Return(INVALID_CALL)),
        Listing::Full => descriptions(format.0).collect(),
        Listing::Empty => Vec::new(),
    };
    if count.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let total = u32::try_from(modes.len()).map_err(|_| state("画面の設定の数"))?;
    let (written, answer) = if out.get() == 0 {
        (total, S_OK)
    } else {
        let room: u32 = abi::read_value(ctx.process(), ctx.env(), count).or_unsupported(API, DxgiCase::BadPointer)?;
        let mut bytes = Vec::new();
        for mode in modes.iter().take(sake::guest::host_len(room)) {
            for word in mode {
                bytes.extend(word.to_le_bytes());
            }
        }
        put(ctx, API, out.get(), &bytes)?;
        if room < total { (room, MORE_DATA) } else { (total, S_OK) }
    };
    put(ctx, API, count.get(), &written.to_le_bytes())?;
    Ok(Reply::Return(answer))
}
