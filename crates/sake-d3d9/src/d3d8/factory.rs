//! d3d8.dll の関数 (Direct3DCreate8) と、IDirect3D8 の方法に貸す状態。

use sake::win::args::Revision;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::Guest;
use sake_d3d9_core::d3d8::factory::Adapters;
use sake_user32::monitors::PRIMARY;

use super::adapter::TABLES;
use super::object::{Kind, new_object};
use super::device::display_mode;
use super::D3d8;

/// 実装している d3d8 の関数。
pub static APIS: [Api; 1] = [
    api!(D3d8, "Direct3DCreate8", direct3d_create8),
];

/// Direct3DCreate8 が受ける版か。
///
/// # 契約
/// - 後: 120・220・221 なら真 @test(sake::guests d3d8caps::the_default_host_matches_windows) @kani(d3d8_versions)
pub(super) const fn accepts(version: u32) -> bool {
    matches!(version, 120 | 220 | 221)
}

/// Direct3DCreate8。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 受ける版なら参照 1 の新しい IDirect3D8、他は NULL。最後のエラーはプロセスの初めの呼び出しで 0 になり、後は変わらない @test(sake::guests d3d8caps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (Revision,)) -> Result<Reply, End>)]
fn direct3d_create8(ctx: &mut Ctx<'_, '_, D3d8>, (version,): (Revision,)) -> Result<Reply, End> {
    if !std::mem::replace(&mut ctx.dll_mut().created, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if !accepts(version.0) {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(new_object(ctx, 1, None, Kind::Factory)?))
}

/// アダプターの問いの方法 ([`sake_d3d9_core::d3d8::factory`]) の借りる状態。
pub(super) fn adapters<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Adapters<'a, Kind> {
    let shown = display_mode(ctx);
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Adapters { objects: &d3d.objects, tables: &TABLES, shown, monitor: PRIMARY, guest: Guest::new(env, process) }
}
