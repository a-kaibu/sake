//! 装置の COM の物を作り、引き、ゲストへ渡す。

use super::super::Winmm;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::*;

/// 参照 1 の新しいオブジェクト。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画のポインタ @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Thing) -> Result<u32, End>)]
pub(super) fn make(ctx: &mut Ctx<'_, '_, Winmm>, thing: Thing) -> Result<u32, End> {
    let addr = ctx.com_object(interface_of(thing))?;
    ctx.dll_mut().audio.things.insert(addr, thing);
    Ok(addr)
}
