//! 装置の面から、持っている値を引く。

use sake::end::End;
use sake::win::api::unsupported;
use sake_dinput_core::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake_dinput_core::handlers;
use sake_input_core::dinput::queue::Shape;
use super::super::Dinput8;
use sake_dinput_core::device::{Device, Front};
use sake_input_core::dinput::edition::Api as Abi;
use sake_dinput_core::object::{Edition, Gear, Kind};
use super::super::needs;
use sake::guest::Va;
use sake::win::Reply;
use super::*;

/// 装置の状態を書き換えられる形で借りる。
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32) -> Result<&mut Device, End>)]
pub(crate) fn device<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    ctx.dll_mut().device(this).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置の種類。
pub(crate) fn gear(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Gear, End> {
    ctx.dll().objects.kind(this).and_then(Kind::gear).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置を作った DLL の世代。
pub(crate) fn edition(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Edition, End> {
    ctx.dll().objects.kind(this).map(Kind::edition).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置の協調レベルに結び付いた前面の様子。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 前面のウィンドウと、装置の協調レベルのウィンドウが活性でなくなった回数 @test(sake::guests dinputfg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32) -> Result<Front, End>)]
pub(crate) fn front(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Front, End> {
    let window = device(ctx, api, this)?.window();
    Ok(needs::front(ctx, window))
}

/// 装置を作った DLL。
pub(crate) fn core_api(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Abi, End> {
    Ok(match edition(ctx, api, this)? {
        Edition::Classic => Abi::Classic,
        Edition::Eight => Abi::Eight,
    })
}

/// 呼び出し側の構造体 `at` の dwSize。
///
/// # 契約
/// - 拒む: 読めない番地なら access violation
/// - 後: NULL は E_POINTER の答え、他は `at` の語 @test(sake::guests dinputcaps::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va) -> Result<Result<u32, Reply>, End>)]
pub(crate) fn asked_size(ctx: &mut Ctx<'_, '_, Dinput8>, at: Va) -> Result<Result<u32, Reply>, End> {
    if at.get() == 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    ctx.read_or_raise(at)
}

/// 装置の据えた形式 (据えていなければ `None`)。
pub(crate) fn shape(ctx: &Ctx<'_, '_, Dinput8>, held: Device) -> Result<Option<Shape>, End> {
    handlers::shape(&ctx.dll().formats, held).map_err(|_| sake::win::state("DirectInput の自作の形式が表に無い"))
}
