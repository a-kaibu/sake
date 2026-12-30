//! ddraw の表示の装置の列挙の表の行と、装置の GUID の読み取り。列挙の中身は [`sake_ddraw_core::drivers`]。

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake_ddraw_core::drivers::{EnumerateA, EnumerateExA, Listing, enumerate_ex_w, enumerate_w, names_display};
use sake_user32::monitors::PRIMARY;

use crate::ddraw::Ddraw;
use crate::ddraw::cases::DdrawCase;

/// 表示の装置の列挙の関数。
pub static APIS: [Api; 4] = [
    api!(Ddraw, "DirectDrawEnumerateA", narrow step(listing) EnumerateA),
    api!(Ddraw, "DirectDrawEnumerateW", narrow pure(listing) enumerate_w),
    api!(Ddraw, "DirectDrawEnumerateExA", narrow step(listing) EnumerateExA),
    api!(Ddraw, "DirectDrawEnumerateExW", narrow pure(listing) enumerate_ex_w),
];

/// 列挙の関数が借りるもの。
const fn listing(ctx: &mut Ctx<'_, '_, Ddraw>) -> Listing {
    Listing { page: ctx.core().code_page, monitor: PRIMARY }
}

/// 作る DirectDraw 本体の装置の GUID の番地 `driver` が、参照機の一つの装置を指すか。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY (1)・DDCREATE_EMULATIONONLY (2)、読めない GUID なら `End`
/// - 後: NULL か全て 0 の GUID (最初の装置) か、列挙がモニターに付いた装置に渡す GUID なら真 @test(sake::guests ddenumex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<bool, End>)]
pub(super) fn is_display(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, driver: u32) -> Result<bool, End> {
    match driver {
        0 => Ok(true),
        1 | 2 => Err(unsupported(api, DdrawCase::OtherDisplayDevice)),
        _ => {
            let bytes = super::api::read_in(ctx, api, driver, 16)?;
            Ok(names_display(bytes.first_chunk().ok_or(sake::win::state("装置の GUID の長さ"))?))
        }
    }
}
