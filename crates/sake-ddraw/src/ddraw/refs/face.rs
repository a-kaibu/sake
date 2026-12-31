//! オブジェクトを作り、呼ばれた顔から本体とインターフェイスの版を引く。

use super::*;

/// 新しい COM の区画を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &Interface, Kind) -> Result<u32, End>)]
pub(in crate::ddraw) fn new_object(ctx: &mut Ctx<'_, '_, Ddraw>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(interface)?;
    let ddraw = ctx.dll_mut();
    let serial = ddraw.made;
    ddraw.made = serial.saturating_add(1);
    ddraw.objects.insert(addr, Object { refs: 1, kind, serial });
    Ok(addr)
}

/// インターフェイス `this` の本体。本体を持たないオブジェクトは自ら。
///
/// # 契約
/// - 後: 版ごとのインターフェイスなら本体の番地、ほかは `this` @test(sake::guests ddfaces::the_default_host_matches_windows)
pub(in crate::ddraw) fn core_of(ddraw: &Ddraw, this: u32) -> u32 {
    ddraw.core_of(this)
}

/// `this` の参照を数えるオブジェクト。IDirect3D は初めに問い合わせた DirectDraw が、テクスチャは面を作った版が数える。
///
/// # 契約
/// - 後: IDirect3D なら DirectDraw のインターフェイス、テクスチャなら面を作った版、ほかは `this` @test(sake::guests ddshare::the_default_host_matches_windows)
pub(in crate::ddraw) fn counted(ddraw: &Ddraw, this: u32) -> u32 {
    ddraw.counted(this)
}

/// DirectDraw のインターフェイス `this` の版。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`
/// - 後: その版 @test(sake::guests ddfaces::the_default_host_matches_windows)
pub(in crate::ddraw) fn draw_version(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<DrawVersion, End> {
    match crate::ddraw::api::kind(ddraw, api, this)? {
        Kind::Device(device) => Ok(device.faces.made()),
        Kind::DrawFace { core: _, version } => Ok(*version),
        Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}
