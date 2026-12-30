//! IDXGIDevice2 の、仕事の終わりの知らせ。面を直に作る CreateSurface と資源の居場所・手放し・取り戻しは `sake-d3d11-core` にある。
//!
//! 実機 (guest/dxgiwork.golden・dxginotify.golden、CI の Windows)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;

use super::cases::DxgiCase;
use super::needs::{self, Named};
use super::{Dxgi, E_INVALIDARG};

/// IDXGIDevice2::EnqueueSetEvent。
///
/// sake の描画は呼んだ時に終わるので、イベントはすぐに立つ。
///
/// # 契約
/// - 拒む: 装置でない、イベントでない物のハンドルなら `End`
/// - 後: ハンドルが NULL か開いていなければ E_INVALIDARG。他はイベントを立てて S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle)) -> Result<Reply, End>)]
pub(super) fn enqueue_set_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this, event): (ComObject, Handle)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice2::EnqueueSetEvent";
    ctx.dll().device(API, this.0)?;
    let object = match needs::named(ctx, event) {
        Named::Event(object) => object,
        Named::Other => return Err(unsupported(API, DxgiCase::EventHandle)),
        Named::Nothing => return Ok(Reply::Return(E_INVALIDARG)),
    };
    needs::raise(ctx, object)?;
    Ok(Reply::Return(S_OK))
}
