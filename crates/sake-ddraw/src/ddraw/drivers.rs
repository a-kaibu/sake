//! ddraw の表示の装置の列挙の表の行と、装置の GUID の読み取り。列挙の中身は [`sake_ddraw_core::drivers`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_ddraw_core::drivers::{EnumerateA, EnumerateExA, Listing, enumerate_ex_w, enumerate_w};
use sake_user32::monitors::PRIMARY;

use crate::ddraw::Ddraw;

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
