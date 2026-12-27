//! 出力の画面の設定の一覧 (IDXGIOutput::GetDisplayModeList)。
//!
//! CI の Windows (guest/dxgimodes.golden): 画面へ出せる形なら、一覧は EnumDisplaySettingsA の 32 ビットの設定と同じ 13 の大きさが
//! 同じ順に並び、刷新の速さは 64/1、走査は順次、拡大の仕方は決めない。求める形はどれでも並びは同じで、求めた形を写す。出せない形の
//! 一覧は空で成功する。最後のエラーは変えない。

use sake_d3d11_core::modes::{Listed, Rate};
use super::object::{put, put_words};
use sake_d3d11_core::modes::{Listing, Unmeasured, descriptions, listing, written};
use super::{Dxgi, INVALID_CALL, MORE_DATA};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DxgiFormat, Flags};
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_gdi32::windowed::refresh::FREQUENCY;
use sake_user32::display::SIZES;
use sake::win::{Reply, state};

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
    let modes: Vec<[u32; 7]> = match listing(Listed { format: format.0, flags: flags.0 }).map_err(|unmeasured| match unmeasured {
        Unmeasured::Flags => unsupported(API, DxgiCase::ModeFlags),
        Unmeasured::Format => unsupported(API, DxgiCase::ModeFormat),
    })? {
        Listing::Invalid => return Ok(Reply::Return(INVALID_CALL)),
        Listing::Full => descriptions(&SIZES, Rate(FREQUENCY), format.0),
        Listing::Empty => Vec::new(),
    };
    if count.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let total = u32::try_from(modes.len()).map_err(|_| state("画面の設定の数"))?;
    let room: Option<u32> = if out.get() == 0 { None } else { Some(abi::read_value(ctx.process(), ctx.env(), count).or_unsupported(API, DxgiCase::BadPointer)?) };
    let (count_out, enough) = written(total, room);
    if room.is_some() {
        put_words(ctx, API, out, modes.into_iter().take(sake::guest::host_len(count_out)).flatten())?;
    }
    put(ctx, API, count.get(), &count_out.to_le_bytes())?;
    Ok(Reply::Return(if enough { S_OK } else { MORE_DATA }))
}
