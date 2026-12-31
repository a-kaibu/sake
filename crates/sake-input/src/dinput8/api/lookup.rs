//! 装置の面から、持っている値を引く。

use sake::end::End;
use sake::win::api::unsupported;
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use sake_dinput_core::device::{Before, Device, Front, Standing};
use sake_input_core::dinput::edition::Api as Abi;
use sake::win::ole32::shared::BodyId;
use sake_dinput_core::object::{Edition, Gear, Kind};
use super::super::needs;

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

/// `edition` の装置を取得する前の、最後のエラーに効く様子。
///
/// # 契約
/// - 後: dinput.dll は、どれかの dinput.dll の装置を取得していて失っていないか。dinput8.dll は、dinput8.dll の装置をまだ取得したことが無いか @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows)
pub(super) fn before(ctx: &Ctx<'_, '_, Dinput8>, edition: Edition) -> Before {
    match edition {
        Edition::Eight => Before::Eight { first: !ctx.dll().acquired },
        Edition::Classic => Before::Classic {
            others: ctx.dll().objects.kinds().into_iter().any(|kind| {
                matches!(kind, Kind::Device(Edition::Classic, _, device)
                    if matches!(device.standing(needs::front(ctx, device.window())), Standing::Acquired { .. }))
            }),
        },
    }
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

/// 装置の番号。
pub(super) fn identity(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<BodyId, End> {
    ctx.dll().objects.identity(this).ok_or(unsupported(api, Dinput8Case::NotDevice))
}
