//! ddraw の関数の表、オブジェクトを引くこと、DirectDraw の作る方法。作る関数と問い合わせは core の処理、参照の数は [`super::refs`]。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

mod codes;
mod guest;
pub(super) use codes::{DD_OK, E_INVALIDARG};
pub(super) use guest::{read_in, read_words, write_out};

use crate::ddraw::cases::DdrawCase;
use sake::win::abi::{self, Guest};

use sake_ddraw_core::create::Create;
use sake_ddraw_core::create::direct_draw::{DirectDrawCreate, DirectDrawCreateEx, FreeClipper};
use super::refs::core_of;
use super::{Device, Kind, Surface};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::{Va, host_len};
use sake::win::api::{Api, api, unsupported};

use super::surface::surfaces;

/// 実装している ddraw の関数。
pub static APIS: [Api; 4] = [
    api!(Ddraw, "DirectDrawCreate", narrow step(surfaces) Create<DirectDrawCreate>, loads Unmeasured),
    api!(Ddraw, "DirectDrawCreateClipper", narrow step(surfaces) Create<FreeClipper>, loads Unmeasured),
    api!(Ddraw, "DirectDrawCreateEx", narrow step(surfaces) Create<DirectDrawCreateEx>, loads Unmeasured),
    api!(Ddraw, "GetSurfaceFromDC", narrow step(surfaces) sake_ddraw_core::hosted::SurfaceFromDc),
];

/// オブジェクトの状態。DirectDraw のオブジェクトでなければ扱わない使い方。
pub(super) fn kind<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    ddraw.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))
}

/// その DirectDraw の本体の状態。Initialize の前でも返すのは、QueryInterface と参照の数のように物の形だけを扱う所のため。
pub(super) fn body<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let core = core_of(ddraw, this);
    let Kind::Device(device) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// その DirectDraw の本体の状態。
pub(super) fn device<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let device = body(ddraw, api, this)?;
    // Initialize の前に何を返すか測った方法は、[`not_initialized`] で先に答える。
    if device.pending {
        return Err(unsupported(api, DdrawCase::Uninitialized));
    }
    Ok(device)
}

/// その面の状態。
pub(super) fn surface<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Surface, End> {
    let core = core_of(ddraw, this);
    let Kind::Surface(surface) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(surface)
}
