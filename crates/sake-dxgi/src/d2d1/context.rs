//! 装置の文脈 (ID2D1DeviceContext) の作り方と、描画先に無い方法。
//!
//! 描く方法と状態の方法は、ウィンドウや合わせた描画先と同じ関数 ([`super::draw`]、[`super::state`]) が答える。描く先の無い文脈は、大きさも形式も 0 で、
//! 描く方法が誤りを覚える (guest/d2dcontext.golden と d2dunset.golden)。

use super::D2d1;
use super::cases::D2d1Case;
use super::device::device;
use super::factory::DPI;
use super::form::Format;
use super::object::{Object, Thing, create, given};
use super::target::{Place, Target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

/// 測った選択肢 (D2D1_DEVICE_CONTEXT_OPTIONS) の全ての印。
const KNOWN_OPTIONS: u32 = 3;

/// ID2D1Device::CreateDeviceContext。
///
/// # 契約
/// - 拒む: 装置のポインタでないか、NULL の出力先か、測っていない選択肢なら `End`
/// - 後: 装置の、描く先の無い文脈を作って S_OK。一インチの点の数は 96 @test(sake::guests d2dcontext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn create_device_context(ctx: &mut Ctx<'_, '_, D2d1>, (this, options, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Device::CreateDeviceContext";
    let factory = device(ctx.dll_mut(), API, this.0)?.factory;
    given(API, &[out])?;
    if options.0 & !KNOWN_OPTIONS != 0 {
        return Err(unsupported(API, D2d1Case::UnmeasuredOptions));
    }
    let made = Target::new(factory, Place::Context, ([0, 0], Format { code: 0, alpha: 0 }), [DPI; 2]);
    let made = create(ctx, API, Object::Owned(this.0, Thing::Target(Box::new(made))))?;
    Ok(Reply::after(ctx.write_or_raise(out, &made.to_le_bytes())?, Reply::Return(S_OK)))
}
