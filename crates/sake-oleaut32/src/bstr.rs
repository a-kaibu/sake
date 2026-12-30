//! BSTR の表の行と、実行の文脈を持つ関数 (VARIANT と SAFEARRAY) が使う BSTR の操作。表の関数の処理と決まりは
//! [`sake_oleaut32_core::bstr::calls`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::ended;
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

/// BSTR `string` の写し。NULL は長さ 0 の BSTR になる。
///
/// # 契約
/// - 後: 同じバイトの長さと中身の新しい BSTR で、最後のエラーは 0 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<u32, Stop>)]
pub(super) fn duplicate(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<u32, Stop> {
    let contents = contents(ctx, api, string)?;
    made(ctx, api, contents)
}

/// BSTR `string` の中身のバイト ([`shared::contents`])。
///
/// # 契約
/// - 後: NULL は空 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<Vec<u8>, Stop> {
    let read = shared::contents(ctx, Va::new(string));
    lift(ctx, api, read)
}

/// 中身が `contents` の新しい BSTR ([`shared::made`])。
///
/// # 契約
/// - 後: 中身を写した BSTR @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Vec<u8>) -> Result<u32, Stop>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, contents: Vec<u8>) -> Result<u32, Stop> {
    let made = shared::made(ctx, &contents);
    lift(ctx, api, made)
}

/// BSTR `string` を放す ([`shared::release`])。
///
/// # 契約
/// - 後: NULL は何もしない @test(sake::guests bstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<(), End> {
    shared::release(ctx, Va::new(string)).map_err(|halt| ended(api, halt))
}
