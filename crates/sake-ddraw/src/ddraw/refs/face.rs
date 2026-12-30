//! オブジェクトを作り、呼ばれた顔から本体とインターフェイスの版を引く。

use crate::ddraw::faces::Interfaced as _;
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
    ddraw.objects.get(&this).and_then(|object| object.kind.core()).absent(Absent::NotFound, this)
}

/// `this` の参照を数えるオブジェクト。IDirect3D は初めに問い合わせた DirectDraw が、テクスチャは面を作った版が数える。
///
/// # 契約
/// - 後: IDirect3D なら DirectDraw のインターフェイス、テクスチャなら面を作った版、ほかは `this` @test(sake::guests ddshare::the_default_host_matches_windows)
pub(in crate::ddraw) fn counted(ddraw: &Ddraw, this: u32) -> u32 {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Direct3d { owner, version: _ }) => *owner,
        Some(Kind::Texture { core } | Kind::DeviceFace { core } | Kind::MaterialFace { core }) => *core,
        Some(Kind::Device7(device)) => match device.early.as_ref().map(|early| early.edition) {
            Some(Edition::First { counts }) => counts,
            Some(Edition::Second | Edition::Third) | None => this,
        },
        Some(Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Device(_) | Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::VertexBuffer7(_) | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::ExecuteBuffer(_)) | None => this,
    }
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

/// 面のインターフェイス `this` の版。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`
/// - 後: その版 @test(sake::guests ddfaces::the_default_host_matches_windows)
pub(in crate::ddraw) fn surface_version(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<SurfaceVersion, End> {
    match crate::ddraw::api::kind(ddraw, api, this)? {
        Kind::Surface(surface) => Ok(surface.faces.made()),
        Kind::SurfaceFace { core: _, version } => Ok(*version),
        Kind::Device(_) | Kind::DrawFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// DirectDraw `this` の `version` のインターフェイス。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ本体の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, DrawVersion) -> Result<u32, End>)]
pub(in crate::ddraw) fn draw_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: DrawVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = crate::ddraw::api::body(ctx.dll(), api, core)?.faces.find(core, version) {
        return Ok(known);
    }
    let face = new_object(ctx, version.interface(), Kind::DrawFace { core, version })?;
    set_refs(ctx.dll_mut(), face, 0);
    crate::ddraw::faces::kept(crate::ddraw::api::body_mut(ctx.dll_mut(), api, core)?.faces.add(version, face))?;
    Ok(face)
}

/// 面 `this` の `version` のインターフェイス。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, SurfaceVersion) -> Result<u32, End>)]
pub(in crate::ddraw) fn surface_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: SurfaceVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = crate::ddraw::api::surface(ctx.dll(), api, core)?.faces.find(core, version) {
        return Ok(known);
    }
    let face = new_object(ctx, version.interface(), Kind::SurfaceFace { core, version })?;
    set_refs(ctx.dll_mut(), face, 0);
    crate::ddraw::faces::kept(surface_mut(ctx.dll_mut(), api, core)?.faces.add(version, face))?;
    Ok(face)
}

/// 面 `this` の `version` のテクスチャのインターフェイス。まだ無ければ作る。参照は増やさない。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, TextureVersion) -> Result<u32, End>)]
pub(in crate::ddraw) fn texture_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: TextureVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = crate::ddraw::api::surface(ctx.dll(), api, core)?.textures.find(version) {
        return Ok(known);
    }
    let made = new_object(ctx, version.interface(), Kind::Texture { core })?;
    crate::ddraw::faces::kept(surface_mut(ctx.dll_mut(), api, core)?.textures.add(version, made))?;
    Ok(made)
}

/// 面 `this` の IDirectDrawGammaControl。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面にはいつも同じ番地 @test(sake::guests ddgamma::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(in crate::ddraw) fn gamma_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = crate::ddraw::api::surface(ctx.dll(), api, core)?.gamma.face {
        return Ok(known);
    }
    let made = new_object(ctx, &crate::ddraw::vtables::IDIRECTDRAWGAMMACONTROL, Kind::Gamma { core })?;
    set_refs(ctx.dll_mut(), made, 0);
    surface_mut(ctx.dll_mut(), api, core)?.gamma.face = Some(made);
    Ok(made)
}
