//! IUnknown と IDXGIObject の方法。
use super::*;
use sake_d3d11_core::faces::iid;

/// ゲストの IID を名前にする。
///
/// # 契約
/// - 拒む: 読めないか、測っていない新しいインターフェイスなら `End`
/// - 後: 表に無い IID は `None`、あればその名前 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32) -> Result<Option<Iid>, End>)]
pub(crate) fn read_iid(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, at: u32) -> Result<Option<Iid>, End> {
    use sake::win::abi::{self, Guest};
    let mut bytes = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut bytes).or_unsupported(api, DxgiCase::BadPointer)?;
    match iid(&bytes) {
        Some(Iid::Direct3d10) => Err(unsupported(api, DxgiCase::Direct3d10Interface)),
        Some(Iid::Later) => Err(unsupported(api, DxgiCase::LaterInterface)),
        name => Ok(name),
    }
}
