//! 装置の COM の物を作り、引き、ゲストへ渡す。

use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use super::super::Winmm;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use super::*;

/// `this` のオブジェクトの主なポインタと種類。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `api` の `End`
/// - 後: 主なポインタと種類 @test(sake::guests wasapidev::the_default_host_matches_windows)
pub(super) fn thing(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<(u32, Thing), End> {
    let audio = &ctx.dll().audio;
    let main = audio.seconds.get(&this).copied().absent(Absent::NotFound, this);
    audio.things.counted_value(main).map(|thing| (main, thing)).ok_or(unsupported(api, WinmmCase::AudioNotObject))
}

/// 参照 1 の新しいオブジェクト。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画のポインタ @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Thing) -> Result<u32, End>)]
pub(super) fn make(ctx: &mut Ctx<'_, '_, Winmm>, thing: Thing) -> Result<u32, End> {
    let addr = ctx.com_object(interface_of(thing))?;
    ctx.dll_mut().audio.things.counted_insert(addr, thing);
    Ok(addr)
}

/// `api` の出力先 `out` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End` (Windows で測っていない)
/// - 後: `out` へ `bytes` を書いた @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), bytes).or_unsupported(api, WinmmCase::UnwritableAudioOut)
}

/// ポインタの出力先 `out` へ NULL を書いて、失敗 `answer` を答える。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: `out` は NULL で、答えは `answer` @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn refuse(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32, answer: u32) -> Result<Reply, End> {
    put(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(answer))
}

/// ゲストのメモリの GUID の 16 バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `End`
/// - 後: `addr` からの 16 バイト @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Wanted, End>)]
pub(super) fn wanted(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<Wanted, End> {
    let mut iid = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut iid).or_unsupported(api, WinmmCase::UnreadableAudioArgument)?;
    Wanted::of(&iid).ok_or(unsupported(api, WinmmCase::AudioInterface))
}

/// `main` のオブジェクト `thing` の、もう一つのポインタ (無ければ作る)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: オブジェクトが生きている間は同じポインタ @test(sake::guests wasapiface::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Thing) -> Result<u32, End>)]
pub(super) fn second(ctx: &mut Ctx<'_, '_, Winmm>, main: u32, thing: Thing) -> Result<u32, End> {
    if let Some(second) = second_of(&ctx.dll().audio.seconds, main) {
        return Ok(second);
    }
    let second = ctx.com_object(second_interface_of(thing))?;
    ctx.dll_mut().audio.seconds.insert(second, main);
    Ok(second)
}

/// 主なポインタ `main` の、もう一つのポインタ。
///
/// # 契約
/// - 拒む: 作っていなければ `None`
/// - 後: 作ったポインタ @test(sake::guests wasapiface::the_default_host_matches_windows)
pub(super) fn second_of(seconds: &BTreeMap<u32, u32>, main: u32) -> Option<u32> {
    seconds.iter().find(|(_, held)| **held == main).map(|(second, _)| *second)
}
