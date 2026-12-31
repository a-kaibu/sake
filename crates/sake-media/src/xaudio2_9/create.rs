//! XAudio2Create と XAudio2CreateWithVersionInfo。xaudio2_8.dll の同じ名前の関数も、ここで動く。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_xaudio2_core::control::objects::{self, IID_IUNKNOWN, IID_IXAUDIO27, fresh};
use sake_xaudio2_core::engine::{Engine, Idling};
use sake_xaudio2_core::quantum::Quantum;

use super::engine::unknown_of;
use super::state::{Generation, Xaudio2, controlling};

/// 実装している xaudio2_9 の関数。
pub(crate) static APIS: [Api; 2] = [
    api!(Xaudio2_9, "XAudio2Create", narrow step(controlling) objects::Create),
    api!(Xaudio2_9, "XAudio2CreateWithVersionInfo", narrow step(controlling) objects::CreateWithVersion),
];

/// 2.7 のエンジン (Initialize を呼ぶ前)。`iid` が IXAudio2 (2.7) でも IUnknown でもなければ `None`。IUnknown は別のポインタで
/// 返し、参照の数は共通。
pub(super) fn legacy(ctx: &mut Ctx<'_, '_, Xaudio2>, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if iid != IID_IXAUDIO27 && iid != IID_IUNKNOWN {
        return Ok(None);
    }
    let engine = ctx.com_object(&super::legacy_vtables::IXAUDIO2)?;
    let asked = ctx.now();
    ctx.dll_mut().engines.insert(engine, fresh(Engine::new(Quantum::Hundredth, Idling::Ticks), Generation::Legacy { initialized: false }, asked));
    Ok(Some(if iid == IID_IUNKNOWN { unknown_of(ctx, engine)? } else { engine }))
}
