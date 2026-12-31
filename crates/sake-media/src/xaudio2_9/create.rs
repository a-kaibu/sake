//! XAudio2Create と XAudio2CreateWithVersionInfo。xaudio2_8.dll の同じ名前の関数も、ここで動く。

use sake_xaudio2_core::args::{CreateFlags, NtdiVersion, Processor};
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_xaudio2_core::engine::{Engine, Idling};
use sake_xaudio2_core::quantum::Quantum;

use super::engine::{IID_IXAUDIO27, unknown_of};
use super::state::{Generation, Instance, Xaudio2};
use sake::win::ole32::com::IID_IUNKNOWN;
use super::{REFUSED, S_OK};

/// 実装している xaudio2_9 の関数。
pub(crate) static APIS: [Api; 2] = [
    api!(Xaudio2_9, "XAudio2Create", create),
    api!(Xaudio2_9, "XAudio2CreateWithVersionInfo", create_with_version),
];

/// XAUDIO2_DEBUG_ENGINE。
const DEBUG: u32 = 1;
/// XAUDIO2_STOP_ENGINE_WHEN_IDLE。
const IDLES: u32 = 0x2000;
/// XAUDIO2_1024_QUANTUM。
const LONG_QUANTUM: u32 = 0x8000;

/// XAudio2Create — エンジンを作る。出力先が NULL か知らない旗なら、出力先と最後のエラーを残して XAUDIO2_E_INVALID_CALL。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (Va, CreateFlags, Processor)) -> Result<Reply, End>)]
pub(crate) fn create(ctx: &mut Ctx<'_, '_, Xaudio2>, (out, CreateFlags(flags), Processor(_processor)): (Va, CreateFlags, Processor)) -> Result<Reply, End> {
    if out.get() == 0 || flags & !(DEBUG | IDLES | LONG_QUANTUM) != 0 {
        return Ok(Reply::Return(REFUSED));
    }
    let engine = ctx.com_object(&super::vtables::IXAUDIO2)?;
    if let Err(reply) = ctx.write_or_raise(out, &engine.to_le_bytes())? {
        return Ok(reply);
    }
    let quantum = if flags & LONG_QUANTUM == 0 { Quantum::Hundredth } else { Quantum::Thousand24 };
    let idling = if flags & IDLES == 0 { Idling::Ticks } else { Idling::Stops };
    keep(ctx, engine, Engine::new(quantum, idling), Generation::Current);
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// XAudio2CreateWithVersionInfo — 使う Windows の版 (NTDDI) を添えて作る。版に依らない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (Va, CreateFlags, Processor, NtdiVersion)) -> Result<Reply, End>)]
pub(crate) fn create_with_version(ctx: &mut Ctx<'_, '_, Xaudio2>, (out, CreateFlags(flags), Processor(processor), NtdiVersion(_version)): (Va, CreateFlags, Processor, NtdiVersion)) -> Result<Reply, End> {
    create(ctx, (out, CreateFlags(flags), Processor(processor)))
}

/// 作ったエンジン `engine` を覚える。
fn keep(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, made: Engine, generation: Generation) {
    let asked = ctx.now();
    ctx.dll_mut().engines.insert(engine, Instance { refs: 1, unknown: None, engine: made, service: None, awaited: false, asked, heard: BTreeMap::new(), generation });
}

/// 2.7 のエンジン (Initialize を呼ぶ前)。`iid` が IXAudio2 (2.7) でも IUnknown でもなければ `None`。IUnknown は別のポインタで
/// 返し、参照の数は共通。
pub(super) fn legacy(ctx: &mut Ctx<'_, '_, Xaudio2>, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if iid != IID_IXAUDIO27 && iid != IID_IUNKNOWN {
        return Ok(None);
    }
    let engine = ctx.com_object(&super::legacy_vtables::IXAUDIO2)?;
    keep(ctx, engine, Engine::new(Quantum::Hundredth, Idling::Ticks), Generation::Legacy { initialized: false });
    Ok(Some(if iid == IID_IUNKNOWN { unknown_of(ctx, engine)? } else { engine }))
}
