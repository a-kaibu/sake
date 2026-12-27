//! 参照が尽きたオブジェクトと子の後始末。

use super::*;

/// 面 `this` に付けた色表・クリッパ・面を外して、参照を手放す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<(), End>)]
pub(in crate::ddraw) fn detach_all(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<(), End> {
    let Some(Object { kind: Kind::Surface(surface), .. }) = ctx.dll_mut().objects.get_mut(&this) else { return Ok(()) };
    let attached = [surface.palette.take(), surface.clipper.take()];
    for held in attached.into_iter().flatten() {
        drop_ref(ctx, held)?;
    }
    // 輪の面を外すとその次の面が付くので、付いた面が無くなるまで外す。つなぎは一度に一つ減り、輪の長さで尽きる。
    while let Some(link) = counted_link(ctx.dll(), this) {
        unhook(ctx, ANY_RELEASE, this, link)?;
    }
    Ok(())
}

/// DirectDraw の本体 `core` が消える前に、残る物を消す。
///
/// 残るのは、DirectDraw の参照を持たない、IDirectDraw・IDirectDraw2 から作った物である。
///
/// # 契約
/// - 拒む: 物を壊せなければ `End`
/// - 後: `core` から作った物が一つも残らない @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 順序: 付けた物を全て外してから、物を消す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
pub(in crate::ddraw) fn destroy_children(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32) -> Result<(), End> {
    let mut held = Vec::new();
    for child in children(ctx.dll(), core) {
        if let Some(Object { kind: Kind::Surface(surface), .. }) = ctx.dll_mut().objects.get_mut(&child) {
            held.extend(std::mem::take(&mut surface.links).into_counted());
        }
    }
    for at in held {
        drop_ref(ctx, at)?;
    }
    for child in children(ctx.dll(), core) {
        detach_all(ctx, child)?;
    }
    // Direct3D 5・6 の装置は描画先の参照を持つので、面より先に消す。
    for child in children(ctx.dll(), core) {
        if let Some(Object { kind: Kind::Device7(device), .. }) = ctx.dll().objects.get(&child)
            && matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::Second | Edition::Third))
        {
            destroy(ctx, api, child)?;
        }
    }
    for child in children(ctx.dll(), core) {
        // 先に消えた連鎖の先頭や根の面と一緒に消えた面は、もう無い。ほかの面と共に消える面は、その面が消す。
        match ctx.dll().objects.get(&child).map(|object| &object.kind) {
            None => {}
            Some(Kind::Surface(surface)) if surface.chain.is_part() => {}
            Some(_) => destroy(ctx, api, child)?,
        }
    }
    Ok(())
}

/// 本体 `core` を消す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか連鎖の輪が壊れていれば `End` (内部の不変条件の違反)。付けた物を手放せなければ `End`
/// - 後: 本体とほかの版のインターフェイスと区画が無くなる。DirectDraw なら残る物も消え、面なら付けた物を手放し、連鎖の先頭なら裏の面も消え、画素のメモリは写しが残れば譲り、残らなければ返す。装置は描画先・テクスチャ・頂点バッファを手放す。作った DirectDraw の参照を手放す @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 順序: 付けた物を外してから表から消し、メモリと区画を返し、最後に作った DirectDraw の参照を手放す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
pub(in crate::ddraw) fn destroy(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32) -> Result<(), End> {
    if matches!(crate::ddraw::api::kind(ctx.dll(), api, core)?, Kind::Device(_)) {
        destroy_children(ctx, api, core)?;
    }
    detach_all(ctx, core)?;
    let removed = ctx.dll_mut().objects.remove(&core).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    ctx.free_com_object(core)?;
    match removed.kind {
        Kind::Device(device) => {
            let Device { d3d, faces, screen_dc, .. } = *device;
            if let Some(dc) = screen_dc {
                crate::ddraw::needs::drop_screen_dc(ctx, sake_gdi32::Hgdi(dc));
            }
            for at in faces.others().into_iter().chain(d3d.all()).flatten() {
                forget(ctx, at)?;
            }
        }
        Kind::Surface(surface) => destroy_surface(ctx, api, core, *surface)?,
        Kind::Palette(Palette { owner, .. }) | Kind::Clipper(Clipper { owner: Some(owner), .. }) => disown(ctx, owner)?,
        Kind::Material(material) => {
            for at in material.faces.all().into_iter().flatten() {
                forget(ctx, at)?;
            }
        }
        Kind::Clipper(Clipper { owner: None, .. }) | Kind::Light(_) => {}
        Kind::Device7(device7) => destroy_device(ctx, *device7)?,
        Kind::Viewport(viewport) => {
            for light in viewport.lights {
                if let Some(Object { kind: Kind::Light(lamp), .. }) = ctx.dll_mut().objects.get_mut(&light) {
                    lamp.viewport = None;
                }
                drop_ref(ctx, light)?;
            }
        }
        Kind::ExecuteBuffer(buffer) => ctx.free_pages(Va::new(buffer.memory))?,
        Kind::VertexBuffer7(vertices) => {
            ctx.free_pages(Va::new(vertices.memory))?;
            disown(ctx, vertices.owner)?;
        }
        Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::DeviceFace { .. } | Kind::MaterialFace { .. } => return Err(state("本体でないものを消した")),
    }
    Ok(())
}

/// 表から外した装置の後始末。描画先 (Direct3D 2 の装置は参照を持たない)・テクスチャ・頂点バッファと、作った DirectDraw の参照を手放し、
/// 渡したほかのインターフェイスを消す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, crate::ddraw::Device7) -> Result<(), End>)]
pub(in crate::ddraw) fn destroy_device(ctx: &mut Ctx<'_, '_, Ddraw>, device: crate::ddraw::Device7) -> Result<(), End> {
    let owns_target = !matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::First { .. }));
    let target = owns_target.then_some(device.surface);
    for held in device.vertex_buffer.into_iter().chain(target).chain(device.textures.iter().map(|(_, texture)| *texture)) {
        drop_ref(ctx, held)?;
    }
    if let Some(early) = device.early {
        for face in early.faces.all().into_iter().flatten() {
            forget(ctx, face)?;
        }
        for view in &early.viewports {
            crate::ddraw::d3d::view::detached(ctx.dll_mut(), *view);
        }
        // 選んだビューポートの参照は Direct3D 6 の装置だけが返す。Direct3D 5 の装置は持ったまま消える (guest/d3d6odd.golden の解放の後)。
        let chosen = early.current.filter(|_| early.edition == sake_ddraw_core::devices::Edition::Third);
        for held in chosen.into_iter().chain(early.viewports) {
            drop_ref(ctx, held)?;
        }
    }
    disown(ctx, device.owner)
}

/// 本体と共に消えるインターフェイスを、表と区画から外す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<(), End>)]
pub(in crate::ddraw) fn forget(ctx: &mut Ctx<'_, '_, Ddraw>, at: u32) -> Result<(), End> {
    ctx.dll_mut().objects.remove(&at);
    ctx.free_com_object(at)
}

/// 表から外した面 `surface` (番地は `core`) の後始末。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Surface) -> Result<(), End>)]
pub(in crate::ddraw) fn destroy_surface(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32, surface: Surface) -> Result<(), End> {
    ctx.dll_mut().handles.forget(core);
    for face in surface.faces.others().into_iter().chain(surface.textures.all()).chain([surface.gamma.face]).flatten() {
        forget(ctx, face)?;
    }
    if let Some(device) = surface.device {
        destroy(ctx, api, device)?;
    }
    match &surface.chain {
        Chain::None | Chain::Back { .. } => {}
        // 先頭はもう表に無いので、裏の面だけをたどる。
        Chain::Front { next, backs: _ } => {
            let mut back = *next;
            while back != core {
                let Chain::Back { next } = std::mem::replace(&mut surface_mut(ctx.dll_mut(), api, back)?.chain, Chain::None) else { return Err(state("連鎖の輪が壊れている")) };
                destroy(ctx, api, back)?;
                back = next;
            }
        }
        Chain::Whole { parts } | Chain::Part { parts } => {
            for part in parts {
                destroy(ctx, api, *part)?;
            }
        }
    }
    let device = crate::ddraw::api::device_mut(ctx.dll_mut(), api, surface.owner.face)?;
    if device.primary == Some(core) {
        device.primary = None;
    }
    if let Some(Backing { pixels, reserved: _ }) = surface.backing
        && surface.owns_backing
    {
        if bequeath(ctx.dll_mut(), pixels, &surface) {
            return Ok(());
        }
        ctx.free_pages(Va::new(pixels))?;
    }
    if let Some(d3d) = surface.d3d7 {
        drop_ref(ctx, d3d)?;
    }
    disown(ctx, surface.owner)
}

/// 消える面 `gone` の画素のメモリ `pixels` と、作った DirectDraw と IDirect3D7 の参照を、同じ画素を見る写し (DuplicateSurface) の一つに譲る。
///
/// 実機: 写しを作っても DirectDraw の参照は増えず、元と写しの最後の一つが消えたときに減る (guest/ddrefs.golden の copy の行)。
///
/// # 契約
/// - 後: 写しが残っていれば、その一つが画素と参照の持ち主になって真。無ければ偽 @test(sake::guests ddrefs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ddraw, u32, &Surface) -> bool)]
pub(in crate::ddraw) fn bequeath(ddraw: &mut Ddraw, pixels: u32, gone: &Surface) -> bool {
    for object in ddraw.objects.values_mut() {
        if let Kind::Surface(surface) = &mut object.kind
            && !surface.owns_backing
            && surface.backing.is_some_and(|backing| backing.pixels == pixels)
        {
            surface.owns_backing = true;
            surface.owner = gone.owner;
            surface.d3d7 = gone.d3d7;
            return true;
        }
    }
    false
}
