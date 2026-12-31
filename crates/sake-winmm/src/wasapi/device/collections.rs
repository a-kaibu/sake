//! 装置の集まりの数と中身。

use sake::win::args::{ComObject, Index};
use super::super::{on_table, E_INVALIDARG, E_POINTER, Thing, put, refuse, thing};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use crate::Winmm;

/// 終端の集まり `this` の終端。
///
/// # 契約
/// - 拒む: 集まりでなければ `api` の `End`
/// - 後: 集まりの持つ終端 @test(sake::guests wasapidev::the_default_host_matches_windows)
pub(super) fn collection(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    match thing(ctx, api, this)? {
        (_, Thing::Collection(device)) => Ok(device),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IMMDeviceCollection::GetCount。
///
/// # 契約
/// - 拒む: 集まりでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は終端の数を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_count(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceCollection::GetCount";
    let count = u32::from(collection(ctx, API, this.0)?.is_some());
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    put(ctx, API, out.get(), &count.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IMMDeviceCollection::Item。
///
/// # 契約
/// - 拒む: 集まりでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。番号が数以上なら NULL を書いて E_INVALIDARG。他は集まりの持つ終端を書いて参照を増やし S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub fn item(ctx: &mut Ctx<'_, '_, Winmm>, (this, number, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceCollection::Item";
    let held = collection(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    match held {
        Some(device) if number.0 == 0 => {
            on_table("IMMDeviceCollection::Item", ctx.dll_mut().audio.things.add(device))?;
            put(ctx, API, out.get(), &device.to_le_bytes())?;
            Ok(Reply::Return(S_OK))
        }
        _ => refuse(ctx, API, out.get(), E_INVALIDARG),
    }
}
