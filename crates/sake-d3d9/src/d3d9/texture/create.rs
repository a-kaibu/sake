//! テクスチャを作る。

use sake_d3d9_core::common::queries::Wanted;
use super::*;
use super::super::image::hosted;

/// 作る段の形。拒む引数なら `None`。
///
/// # 契約
/// - 拒む: 測っていない使い道・置き場所・形式なら `api` の `End`
/// - 後: 拒む引数 (冒頭の一覧) なら `None`、他は大きい順の全ての段の形 @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&str, Request) -> Result<Option<Vec<Shape>>, End>)]
pub(super) fn planned(api: &'static str, request: Request) -> Result<Option<Vec<Shape>>, End> {
    let shape = request.shape;
    let chain = full_chain(Size { width: shape.width, height: shape.height }).max(full_chain(Size { width: shape.depth, height: 1 }));
    let sized = [shape.width, shape.height, shape.depth].iter().all(|edge| (1..=LARGEST).contains(edge));
    let refused = matches!((shape.usage, shape.pool), (USAGE_DYNAMIC, POOL_MANAGED) | (USAGE_RENDERTARGET, POOL_MANAGED | POOL_SYSTEMMEM) | (DYNAMIC_TARGET, POOL_DEFAULT));
    // 自動で作る段は見えず、一段だけのテクスチャになる。
    let auto = shape.usage & USAGE_AUTOGEN != 0;
    let most = if auto { 1 } else { chain };
    if !sized || request.levels > most || refused {
        return Ok(None);
    }
    let cube_refused = shape.format == 0 || shape.usage & USAGE_DEPTH != 0 || shape.pool > POOL_SCRATCH || !Faces(Form::Cube.faces()).fits(shape.bytes()?);
    if request.form == Form::Cube && cube_refused {
        return Ok(None);
    }
    // 立体のテクスチャは、動的でない使い道を持たず、深度の形式と SCRATCH の後の置き場所も持たない (guest/d3d9volume.golden)。
    let volume_refused = shape.format == 0 || shape.format == D16 || !matches!(shape.usage, 0 | USAGE_DYNAMIC) || shape.pool > POOL_SCRATCH;
    if request.form == Form::Volume && volume_refused {
        return Ok(None);
    }
    let scratch = request.form == Form::Volume && (shape.usage, shape.pool) == (0, POOL_SCRATCH);
    if !scratch && !matches!((shape.usage, shape.pool), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_DYNAMIC | USAGE_RENDERTARGET | AUTOGEN_TARGET, POOL_DEFAULT) | (USAGE_DYNAMIC, POOL_SYSTEMMEM) | (USAGE_AUTOGEN, POOL_DEFAULT | POOL_MANAGED)) {
        return Err(unsupported(api, D3d9Case::TextureUsage));
    }
    match crate::d3d9::adapter::TABLES.creatable(Wanted { usage: 0, resource: 3, format: shape.format }) {
        None => return Err(unsupported(api, D3d9Case::UnmeasuredCheck)),
        Some(false) => return Ok(None),
        Some(true) => {}
    }
    // DXT の一番大きい段は、幅も高さも塊の一辺の倍数 (guest/d3d9format.golden)。
    let (side, _) = shape.cell();
    if !shape.width.is_multiple_of(side) || !shape.height.is_multiple_of(side) {
        return Ok(None);
    }
    if !matches!(shape.format, A8R8G8B8 | X8R8G8B8) && shape.converted().is_none() {
        return Err(unsupported(api, D3d9Case::TextureFormat));
    }
    if shape.converted().is_some() && shape.usage & USAGE_RENDERTARGET != 0 {
        return Err(unsupported(api, D3d9Case::TextureUsage));
    }
    let levels = if request.levels == 0 { most } else { request.levels };
    Ok(Some((0..levels).map(|level| Shape { width: level_size(shape.width, Mip(level)), height: level_size(shape.height, Mip(level)), depth: level_size(shape.depth, Mip(level)), ..shape }).collect()))
}

/// 形 `form` の全ての面の段の中身を、面の順に作る。Lock できるテクスチャは一つの領域に [`Faces::layout`] の通りに置く。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらないか、領域を確保できなければ `End`
/// - 後: 領域の先頭 (Lock できないなら `None`) と、画素の全て 0 の、面の順の段 @test(sake::guests d3d9cube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, Form, &[Shape]) -> Result<(Option<Va>, Vec<Image>), End>)]
pub(super) fn build_levels(ctx: &mut Ctx<'_, '_, D3d9>, form: Form, shapes: &[Shape]) -> Result<(Option<Va>, Vec<Image>), End> {
    let all = (0..form.faces()).flat_map(|_| shapes);
    // 立体の段は、Lock できなくても UpdateTexture が写す先なので、ゲストのメモリに置く。
    let hidden = form != Form::Volume && shapes.iter().any(|shape| matches!((shape.usage, shape.pool), (0 | USAGE_RENDERTARGET | USAGE_AUTOGEN | AUTOGEN_TARGET, POOL_DEFAULT)));
    if hidden {
        return Ok((None, all.map(|shape| hosted(*shape)).collect::<Result<_, End>>()?));
    }
    let sizes = shapes.iter().map(|shape| shape.bytes()).collect::<Result<Vec<_>, End>>()?;
    let layout = Faces(form.faces()).layout(&sizes).ok_or(state("テクスチャの全ての段のバイト数"))?;
    let base = ctx.surface_memory(layout.size)?;
    let addresses = layout.addresses(base.get()).ok_or(state("テクスチャの段の番地"))?;
    let images = all.zip(addresses).map(|(shape, at)| Image::new(*shape, Pixels::Guest(Va::new(at)))).collect();
    Ok((Some(base), images))
}

/// 形 `form` のテクスチャを作り、`out` に書く。CreateTexture と CreateCubeTexture の本体。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `api` の `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しいテクスチャ @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Request, [u32; 2]) -> Result<Reply, End>)]
pub(in crate::d3d9) fn create(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, request: Request, [out, shared]: [u32; 2]) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    if shared != 0 {
        return Err(unsupported(api, D3d9Case::SharedHandle));
    }
    let Some(shapes) = planned(api, request)? else {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    let (memory, levels) = build_levels(ctx, request.form, &shapes)?;
    give_child(ctx, api, this, Kind::Texture(Texture::new((this, memory), request, levels)), out)
}

/// IDirect3DDevice9::CreateTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しいテクスチャ @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn create_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: 1 };
    create(ctx, "IDirect3DDevice9::CreateTexture", this.0, Request { form: Form::Flat, shape, levels: levels.0 }, [out.get(), shared.get()])
}

/// IDirect3DDevice9::CreateCubeTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しい立方体のテクスチャ @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn create_cube_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, edge, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: edge.0, height: edge.0, depth: 1 };
    create(ctx, "IDirect3DDevice9::CreateCubeTexture", this.0, Request { form: Form::Cube, shape, levels: levels.0 }, [out.get(), shared.get()])
}
