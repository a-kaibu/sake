//! IDirect3DDevice9: 作ること、作ったときの値を返す方法、裏の面・深度の面。
//!
//! 実機 (guest/d3d9init.golden): 窓の装置は裏の面の大きさ 0 を描く窓のクライアント領域、形式 0 を今の表示の形式、数 0 を 1 とし、
//! 決めた値を D3DPRESENT_PARAMETERS に書き戻す。D3DCAPS9 は振る舞いの旗で変わる ([`super::adapter::device_caps`])。

use sake_raster::geom::Size;
use sake_d3d9_core::d3d9::sizes::identity_ramp;
use sake_d3d9_core::d3d9::device::Device;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake::win::args::Hwnd;
use sake_ordered::BTreeMap;

use super::adapter::TABLES;
use super::chain::{build_chain, hand_made, settle};
use super::object::counts::{pin, retain};
use super::depth::automatic_depth;
use super::image::get_words;
use super::object::Kind;
use sake_d3d9_core::d3d9::present::{FLIP, Present};
use super::state::State;
use super::D3d9;
use sake_d3d9_core::d3d9::reset::used_interval_one;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

pub(super) use sake_d3d9_core::d3d9::image::USAGE_RENDERTARGET;
/// D3DCREATE_FPU_PRESERVE。
const FPU_PRESERVE: u32 = 2;

/// D3DPRESENT_INTERVAL_ONE。
const INTERVAL_ONE: u32 = 1;

/// IDirect3D9::CreateDevice。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、既定のアダプターの HAL でない装置、測っていない振る舞いの旗か D3DPRESENT_PARAMETERS、無い窓、書けない出力先、尽きた資源なら `End`
/// - 後: 決めた D3DPRESENT_PARAMETERS を書き戻し、参照 1 の新しい装置。IDirect3D9 の参照は一つ増え、最後のエラーはプロセスで最初の装置か、間隔が D3DPRESENT_INTERVAL_ONE の装置なら 0、他は ERROR_ACCESS_DENIED、D3DCREATE_FPU_PRESERVE が無ければ x87 の計算は単精度 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, focus, behavior, present, out): (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CreateDevice";
    ctx.dll().factory(API, this.0)?;
    if (adapter.0, kind.0) != (0, 1) {
        return Err(unsupported(API, D3d9Case::DeviceType));
    }
    TABLES.device_caps(behavior.0).ok_or(unsupported(API, D3d9Case::DeviceBehavior))?;
    let asked = Present::from_words(get_words(ctx, API, present.get())?).filter(|asked| asked.swap != FLIP).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    // 描く窓を渡さなければ、焦点の窓に描く。
    let (window, settled) = settle(ctx, API, asked, focus.0)?;
    let made = ctx.com_object(&super::vtables::IDIRECT3DDEVICE9)?;
    let chain = build_chain(ctx, API, made, settled.onto(window))?;
    let first = ctx.dll().chain(API, chain)?.backs.first;
    let depth = automatic_depth(ctx, made, settled)?;
    let state = State::new(depth.is_some(), Size { width: settled.width, height: settled.height });
    let device = Device { factory: this.0, creation: [adapter.0, kind.0, focus.0, behavior.0], chain, depth, target: first, clip_status: [0, u32::MAX], palettes: BTreeMap::new(), gamma: identity_ramp(), implied: BTreeMap::new(), counting: BTreeMap::new(), state, lost: false, used_interval_one: used_interval_one(false, settled.interval) };
    let kept = device.pinned();
    ctx.dll_mut().adopt(made, 1, Kind::Device(Box::new(device)));
    for object in kept {
        pin(ctx.dll_mut(), API, object)?;
    }
    retain(ctx.dll_mut(), API, this.0)?;
    if behavior.0 & FPU_PRESERVE == 0 {
        super::needs::single_precision(ctx)?;
    }
    let again = std::mem::replace(&mut ctx.dll_mut().device_made, true);
    ctx.set_last_error(if again && settled.interval != INTERVAL_ONE { WinError::ACCESS_DENIED } else { WinError::SUCCESS })?;
    hand_made(ctx, API, (present, &settled), (out, made))
}
