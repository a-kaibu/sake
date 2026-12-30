//! BSTR の表の行と、比べる関数が使う BSTR の読み方。表の関数の処理と決まりは
//! [`sake_oleaut32_core::bstr::calls`]。

use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_oleaut32_core::bstr::calls::{
    SysAllocString, SysAllocStringByteLen, SysAllocStringLen, SysFreeString, SysReAllocString, SysReAllocStringLen,
    sys_string_byte_len, sys_string_len,
};
use sake_oleaut32_core::bstr::shared;

use super::answer::{Stop, lift};
use crate::Oleaut32;
use crate::needs::guest;

/// BSTR の関数。
pub static APIS: [Api; 8] = [
    api!(Oleaut32, "SysAllocString", step(guest) SysAllocString),
    api!(Oleaut32, "SysAllocStringByteLen", step(guest) SysAllocStringByteLen),
    api!(Oleaut32, "SysAllocStringLen", step(guest) SysAllocStringLen),
    api!(Oleaut32, "SysFreeString", step(guest) SysFreeString),
    api!(Oleaut32, "SysReAllocString", narrow step(guest) SysReAllocString),
    api!(Oleaut32, "SysReAllocStringLen", narrow step(guest) SysReAllocStringLen),
    api!(Oleaut32, "SysStringByteLen", pure(guest) sys_string_byte_len),
    api!(Oleaut32, "SysStringLen", pure(guest) sys_string_len),
];

/// BSTR `string` の中身のバイト ([`shared::contents`])。
///
/// # 契約
/// - 後: NULL は空 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<Vec<u8>, Stop> {
    let read = shared::contents(ctx, Va::new(string));
    lift(ctx, api, read)
}
