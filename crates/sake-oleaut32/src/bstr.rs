//! BSTR の表の行と、実行の文脈を持つ関数 (VARIANT と SAFEARRAY) が使う BSTR の操作。表の関数の処理と決まりは
//! [`sake_oleaut32_core::bstr::calls`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::bstr::{block_of, byte_room, fill};
use sake::win::step::{Guest, unfaulted};
use sake_num::{Absent, OrAbsent};
use sake_oleaut32_core::bstr::calls::{
    SysAllocString, SysAllocStringByteLen, SysAllocStringLen, SysFreeString, SysReAllocString, SysReAllocStringLen,
    source, sys_string_byte_len, sys_string_len,
};
use sake_oleaut32_core::cases::Oleaut32Case;

use super::answer::{E_OUTOFMEMORY, Stop, failed, word_at};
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

/// ヒープのブロック `block` を、中身が `bytes` バイトの BSTR にする ([`fill`])。
///
/// # 契約
/// - 前: `block` は `bytes` + 6 バイト以上の使っているブロックの先頭 @caller
/// - 拒む: 書けなければ `api` の `End`
/// - 後: BSTR の番地 @test(sake::guests bstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, u32, Option<Vec<u8>>) -> Result<u32, End>)]
fn filled(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, block: u32, bytes: u32, contents: Option<Vec<u8>>) -> Result<u32, End> {
    fill(ctx, api, sake::win::geom::Span { start: block, len: bytes }, contents)?.ok_or(unsupported(api, Oleaut32Case::BstrUnreadable))
}

/// 中身が `bytes` バイトの新しい BSTR。
///
/// # 契約
/// - 拒む: 断られる長さなら `None` (最後のエラーは元のまま)、ヒープに入らなければ `None` で ERROR_NOT_ENOUGH_MEMORY。kome の失敗なら `End`
/// - 後: 中身が `contents` (無ければ書かない) の BSTR で、最後のエラーは 0 @test(sake::guests bstrmore::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, Option<Vec<u8>>) -> Result<Option<u32>, End>)]
fn make(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, bytes: u32, contents: Option<Vec<u8>>) -> Result<Option<u32>, End> {
    let Some(size) = byte_room(bytes) else { return Ok(None) };
    let Some(block) = ctx.heap_alloc(size)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(None);
    };
    let string = filled(ctx, api, block, bytes, contents)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Some(string))
}

/// BSTR `string` のバイトの長さ。NULL は 0。
///
/// # 契約
/// - 拒む: 前の語を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 前の語 @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
fn length(ctx: &mut Ctx<'_, '_, Oleaut32>, string: u32) -> Result<u32, Stop> {
    match block_of(string) {
        Some(block) => word_at(ctx, block),
        None => Ok(0),
    }
}

/// BSTR `string` の写し。NULL は長さ 0 の BSTR になる。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY、長さを読めなければ access violation の答え。読めない中身と kome の失敗なら `End`
/// - 後: 同じバイトの長さと中身の新しい BSTR で、最後のエラーは 0 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<u32, Stop>)]
pub(super) fn duplicate(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<u32, Stop> {
    let contents = contents(ctx, api, string)?;
    made(ctx, api, contents)
}

/// BSTR `string` の中身のバイト。NULL は空。
///
/// # 契約
/// - 拒む: 長さを読めなければ access violation の答え。読めない中身と kome の失敗なら `End`
/// - 後: 前の語の数だけのバイト @test(sake::guests varhold::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<Vec<u8>, Stop> {
    let bytes = length(ctx, string)?;
    let process = ctx.process();
    let read = source(&mut Guest::new(ctx.env(), process), Va::new(string), bytes);
    let contents = match read {
        Ok(contents) => contents,
        Err(halt) => {
            unfaulted(api, halt)?;
            return Err(unsupported(api, Oleaut32Case::BstrUnreadable).into());
        }
    };
    Ok(contents.absent_default(Absent::Omitted))
}

/// 中身が `contents` の新しい BSTR。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: 中身を写した BSTR で、最後のエラーは 0 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Vec<u8>) -> Result<u32, Stop>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, contents: Vec<u8>) -> Result<u32, Stop> {
    let bytes = u32::try_from(contents.len()).map_err(|_| failed(E_OUTOFMEMORY))?;
    make(ctx, api, bytes, Some(contents))?.ok_or(failed(E_OUTOFMEMORY))
}

/// BSTR `string` を放す。
///
/// # 契約
/// - 拒む: NULL でも BSTR でもない番地なら `api` の `End`
/// - 後: NULL なら何もしない (最後のエラーも変えない)。他はブロックを解放して最後のエラーを 0 にする @test(sake::guests bstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<(), End> {
    let Some(block) = block_of(string) else { return Ok(()) };
    if !ctx.heap_free(block) {
        return Err(unsupported(api, Oleaut32Case::BstrNotAllocated));
    }
    ctx.set_last_error(WinError::SUCCESS)
}
