//! 描画が読み書きするゲストのメモリ: 頂点と番号、テクスチャ、描く先と深度。

use super::*;

/// `len` バイトを `from` から読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 読んだバイト @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(in crate::d3d8) fn read(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, len: u32) -> Result<Vec<u8>, End> {
    abi::read_vec(ctx.process(), ctx.env(), Va::new(from), host_len(len)).or_unsupported(api, D3d8Case::UnreadableArgs)
}

/// `from` からの `len` バイトの、幅 `width` の番号。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 並びの順の番号 @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Width) -> Result<Vec<u32>, End>)]
pub(super) fn read_indices(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, len: u32, width: Width) -> Result<Vec<u32>, End> {
    Ok(width.numbers(&read(ctx, api, from, len)?))
}

/// 装置 `this` の使う段のテクスチャの、ゲストのメモリの画素を写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、読めない画素なら `api` の `End`
/// - 後: 使う段のテクスチャのどの大きさも写しを持つ @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 初めの方の段だけ写して止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<(), End>)]
pub(super) fn see_textures(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<(), End> {
    let state = &ctx.dll().device(api, this)?.state;
    for texture in bound(state).into_iter().filter(|texture| *texture != 0) {
        let mut unseen = Vec::new();
        for (index, image) in ctx.dll().texture(api, texture)?.images.iter().enumerate() {
            if let Image { shape, place: Place::Guest(base), seen: None, .. } = image {
                unseen.push((index, base.get(), shape.bytes().ok_or(sake::win::state("面のバイト数"))?));
            }
        }
        for (index, from, len) in unseen {
            let pixels = read(ctx, api, from, len)?;
            if let Some(image) = ctx.dll_mut().texture_mut(api, texture)?.images.get_mut(index) {
                image.seen = Some(pixels);
            }
        }
    }
    Ok(())
}

/// 描く先の面 `target` の画素を取り出す。
///
/// # 契約
/// - 拒む: 面でないか、読めなければ `api` の `End`
/// - 後: 画素。ホストのメモリの面は空になる (描いた後に [`store`] で戻す) @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Vec<u8>, End>)]
pub(super) fn lift(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, target: u32) -> Result<Vec<u8>, End> {
    if let Place::Host(pixels) = &mut Spot::Object(target).look_mut(ctx.dll_mut(), api)?.place {
        return Ok(std::mem::take(pixels));
    }
    load(ctx, api, Spot::Object(target))
}

/// 深度の面 `depth` の画素を、描くときの置き場として取り出す。[`put_depths`] で戻すまで面の置き場は空である。
///
/// # 契約
/// - 拒む: 深度の面でなければ `api` の `End`
/// - 後: 画素ごとの深度とステンシル。CPU が Lock できる面はゲストのメモリの画素から作る @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8depth::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Vec<u32>, End>)]
pub(in crate::d3d8) fn take_depths(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, depth: u32) -> Result<Vec<u32>, End> {
    let image = ctx.dll_mut().image_mut(api, depth)?;
    let (shape, format) = (image.shape, image.shape.format);
    match &mut image.place {
        Place::Depth(pixels) => Ok(std::mem::take(pixels)),
        Place::Guest(_) if format == D16_LOCKABLE => {
            let pixels = load(ctx, api, Spot::Object(depth))?;
            let (pitch, _) = shape.rows().ok_or(state("面の行の幅"))?;
            Ok(widened(&pixels, Lines { pitch: host_len(pitch), width: host_len(shape.width) }))
        }
        Place::Guest(_) | Place::Host(_) => Err(unsupported(api, D3d8Case::DrawState)),
    }
}

/// [`take_depths`] で取り出した置き場 `depths` を深度の面 `depth` へ戻す。
///
/// # 契約
/// - 拒む: 深度の面でなければ `api` の `End`
/// - 後: 面の深度が `depths` @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8depth::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Vec<u32>) -> Result<(), End>)]
pub(in crate::d3d8) fn put_depths(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, depth: u32, depths: Vec<u32>) -> Result<(), End> {
    let image = ctx.dll_mut().image_mut(api, depth)?;
    let shape = image.shape;
    match &mut image.place {
        Place::Depth(pixels) => {
            *pixels = depths;
            Ok(())
        }
        Place::Guest(_) if shape.format == D16_LOCKABLE => {
            let mut pixels = load(ctx, api, Spot::Object(depth))?;
            let (pitch, _) = shape.rows().ok_or(state("面の行の幅"))?;
            narrow(&depths, &mut pixels, Lines { pitch: host_len(pitch), width: host_len(shape.width) });
            store(ctx, api, Spot::Object(depth), pixels)
        }
        Place::Guest(_) | Place::Host(_) => Err(unsupported(api, D3d8Case::DrawState)),
    }
}
