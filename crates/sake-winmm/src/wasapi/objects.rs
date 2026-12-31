//! 装置の COM の物を作り、引き、ゲストへ渡す。

use sake_num::{Absent, OrAbsent};
use super::super::Winmm;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::*;

/// `this` のオブジェクトの主なポインタと種類。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `api` の `End`
/// - 後: 主なポインタと種類 @test(sake::guests wasapidev::the_default_host_matches_windows)
pub(super) fn thing(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<(u32, Thing), End> {
    let audio = &ctx.dll().audio;
    let main = audio.seconds.get(&this).copied().absent(Absent::NotFound, this);
    audio.things.value(main).map(|thing| (main, thing)).ok_or(unsupported(api, WinmmCase::AudioNotObject))
}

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
