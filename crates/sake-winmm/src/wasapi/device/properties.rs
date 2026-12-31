//! 装置の番号の文字列・状態・向きと、property store の値。

use sake::win::args::{AccessMask, ComObject};
use super::super::{on_table, E_INVALIDARG, E_POINTER, Thing, make, put, refuse, thing};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use crate::{Winmm, needs};
use super::*;

/// IMMDevice::OpenPropertyStore。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。使い方が 3 以上なら NULL を書いて E_INVALIDARG。他は、終端が使い方ごとに一つずつ持ち続ける名前の項目を書いて参照を増やし S_OK @test(sake::guests wasapidev::the_default_host_matches_windows) @test(sake::guests wasapiface::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, AccessMask, Va)) -> Result<Reply, End>)]
pub fn open_property_store(ctx: &mut Ctx<'_, '_, Winmm>, (this, access, out): (ComObject, AccessMask, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDevice::OpenPropertyStore";
    let (main, mut held) = device(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(kept) = usize::try_from(access.0).ok().and_then(|access| held.get_mut(access)) else {
        return refuse(ctx, API, out.get(), E_INVALIDARG);
    };
    let known = *kept;
    let store = if let Some(store) = known { store } else { make(ctx, Thing::Store)? };
    if known.is_none() {
        *kept = Some(store);
        on_table("IMMDevice::OpenPropertyStore", ctx.dll_mut().audio.things.put(main, Thing::Device(held)))?;
    }
    on_table("IMMDevice::OpenPropertyStore", ctx.dll_mut().audio.things.add(store))?;
    put(ctx, API, out.get(), &store.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// `text` の、CoTaskMemAlloc の新しい UTF-16 の文字列。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `End`
/// - 後: 終わりの 0 の付いた文字列の番地 @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &str) -> Result<u32, End>)]
pub(super) fn string(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, text: &str) -> Result<u32, End> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    needs::task_block(ctx, api, &bytes)
}

/// IMMDevice::GetId。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は番号の新しい文字列を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_id(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDevice::GetId";
    device(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let text = string(ctx, API, ID)?;
    put(ctx, API, out.get(), &text.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IMMDevice::GetState。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は DEVICE_STATE_ACTIVE を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_state(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IMMDevice::GetState", (this, out), ACTIVE)
}

/// IMMEndpoint::GetDataFlow。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は eRender を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_data_flow(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IMMEndpoint::GetDataFlow", (this, out), RENDER)
}

/// 終端 `this` の変わらない語 `word` を `out` へ書く。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は `word` を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, (ComObject, Va), u32) -> Result<Reply, End>)]
pub(super) fn told(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (this, out): (ComObject, Va), word: u32) -> Result<Reply, End> {
    device(ctx, api, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    put(ctx, api, out.get(), &word.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IPropertyStore::GetValue。
///
/// # 契約
/// - 拒む: 名前の項目でないポインタ、読めないか測っていない項目 ([`Property::of`])、書けない出力先なら `End`
/// - 後: 名前の新しい文字列を VT_LPWSTR の PROPVARIANT に書いて (他の欄は 0) S_OK。最後のエラーは [`Property::error`] @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub fn get_value(ctx: &mut Ctx<'_, '_, Winmm>, (this, key, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetValue";
    if !matches!(thing(ctx, API, this.0)?, (_, Thing::Store)) {
        return Err(unsupported(API, WinmmCase::AudioNotObject));
    }
    let mut set = [0u8; 16];
    let mut number = [0u8; 4];
    for (at, bytes) in [(key, &mut set[..]), (key.wrapping_add(16), &mut number[..])] {
        abi::read_into(ctx.process(), ctx.env(), at, bytes).or_unsupported(API, WinmmCase::UnreadableAudioArgument)?;
    }
    let property = Property::of(&set, u32::from_le_bytes(number)).ok_or(unsupported(API, WinmmCase::AudioProperty))?;
    let text = string(ctx, API, property.text())?;
    let value: Vec<u8> = [VT_LPWSTR, 0, text, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, API, out.get(), &value)?;
    if let Some(error) = property.error() {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(S_OK))
}
