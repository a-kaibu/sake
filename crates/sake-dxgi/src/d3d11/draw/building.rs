//! 結び付けた状態から描くプログラムと描く先を作る。
use super::*;

/// 段 `stage` に結び付いたシェーダの命令。
///
/// # 契約
/// - 拒む: シェーダが無いか、命令が読めなければ `End`
/// - 後: 読んだ命令 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline<Id>, Stage) -> Result<Rc<Recipe>, End>)]
pub(in crate::d3d11) fn code(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>, stage: Stage) -> Result<Rc<Recipe>, End> {
    let id = pipeline.at(Slot::Shader(stage)).ok_or(unsupported(api, D3d11Case::DrawStages))?;
    let Kind::Child(Child::Shader(shader)) = &dxgi.object(id)?.kind else { return Err(state("段に結び付いたシェーダ")) };
    shader.code.as_ref().map(Rc::clone).ok_or(unsupported(api, D3d11Case::ShaderCode))
}

/// 資源 `id` の `span` のうち、中身の終わりまでのバイト。
///
/// # 契約
/// - 拒む: 資源でないか、読めなければ `End`
/// - 後: 中身の外の分だけ短い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Span) -> Result<Vec<u8>, End>)]
pub(in crate::d3d11) fn part(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, span: Span) -> Result<Vec<u8>, End> {
    let whole = ctx.dll().resource_of(id)?.levels.first().ok_or(state("資源の段が無い"))?.slice;
    match span.within(whole) {
        Some(Span { offset, len }) => store::read(ctx, id, offset, len),
        None => Ok(Vec::new()),
    }
}

/// 段 `stage` の命令の読む、定数のバッファの中身。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 口ごとの、命令の宣言した数までの定数。結び付いていない口と、見せる範囲の外は無い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Stage, Rc<Recipe>) -> Result<paint::Program, End>)]
pub(in crate::d3d11) fn program(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, stage: Stage, code: Rc<Recipe>) -> Result<paint::Program, End> {
    let mut constants = Vec::new();
    for (slot, count) in code.constants() {
        let pipeline = ctx.dll().pipeline(context)?;
        let mut words = Vec::new();
        if let Some(id) = pipeline.at(Slot::Constants(stage, slot)) {
            let [first, shown] = pipeline.ranges.get(&(stage, slot)).copied().absent(Absent::Unset, [0, u32::MAX]);
            let bytes = part(ctx, id, Span::of(Elements { base: 0, size: CONSTANT }, Run { first, count: count.min(shown) }))?;
            for constant in bytes.as_chunks::<4>().0.as_chunks::<4>().0 {
                words.push(constant.map(u32::from_le_bytes));
            }
        }
        constants.push((slot, words));
    }
    Ok(paint::Program::new(code, constants))
}

/// 段 `stage` のシェーダの読むテクスチャと取り方。
///
/// # 契約
/// - 拒む: 2D の一枚か枚の並びなど宣言で読める次元でない資源、宣言と合わない見え方、答えを確かめていない形か取り方なら `End`
/// - 後: 口ごとのテクスチャと取り方。結び付いていない資源は `None` @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11sheets::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (Stage, &Recipe)) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End>)]
pub(super) fn sheets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (stage, code): (Stage, &Recipe)) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End> {
    let refused = || unsupported(api, D3d11Case::DrawTexture);
    let (mut textures, mut samplers) = (Vec::new(), Vec::new());
    for &slot in code.views() {
        let dxgi = ctx.dll();
        let Some(id) = dxgi.pipeline(context)?.at(Slot::Resource(stage, slot)) else { continue };
        let view = dxgi.view_of(id).ok_or(state("資源の口の見え方が無い"))?;
        let ((first, count), (slice, slices)) = (view.range.mips, view.range.slices);
        let resource = dxgi.resource_of(view.resource)?;
        // 宣言の次元の見え方だけを読む。
        let form = code.form(slot);
        let wanted = match form {
            Form::Line => Dimension::Line,
            Form::Lines => Dimension::Lines,
            Form::Plane => Dimension::Plane,
            Form::Planes => Dimension::Planes,
            Form::Volume => Dimension::Volume,
            Form::Cube => Dimension::Cube,
        };
        let class = code.class(slot);
        let texels = texels(view.format).filter(|texels| texels.class() == class && view.dimension == wanted && resource.samples == 1).ok_or_else(refused)?;
        let surfaces = if form == Form::Volume {
            let mut levels = Vec::new();
            for mip in (Slots { start: first, count }).range() {
                let part = resource.at(Subresource { level: mip, slice: 0 }).ok_or_else(refused)?;
                let [_, _, depth] = part.level.size;
                let slices = (0..depth).map(|z| part.deeper(z).and_then(surface)).collect::<Option<Vec<_>>>().ok_or_else(refused)?;
                levels.push(slices);
            }
            Surfaces::Volume(levels)
        } else {
            let mut layers = Vec::new();
            for slice in (Slots { start: slice, count: slices }).range() {
                let mut levels = Vec::new();
                for mip in (Slots { start: first, count }).range() {
                    levels.push(resource.at(Subresource { level: mip, slice }).and_then(surface).ok_or_else(refused)?);
                }
                layers.push(levels);
            }
            if form == Form::Cube {
                // 立方体は 8 ビットの形の 6 面だけを持てる。
                let Texels::Octets(kind) = texels else { return Err(refused()) };
                Surfaces::Cube(kind, <[Vec<Slab>; 6]>::try_from(layers).map_err(|_| refused())?)
            } else {
                Surfaces::Layers(layers)
            }
        };
        let memory = store::contents(ctx, view.resource)?;
        textures.push((slot, Texture { memory, texels, surfaces, truncates: false, line: form.is_line() }));
    }
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    for &slot in code.samplers() {
        samplers.push((slot, sampler(words(dxgi, pipeline, Slot::Sampler(stage, slot), Class::Sampler)).ok_or(unsupported(api, D3d11Case::DrawSampler))?));
    }
    for tap in code.taps() {
        let texture = textures.iter().find(|(slot, _)| usize::try_from(*slot) == Ok(tap.view)).map(|(_, texture)| texture);
        let sampler = samplers.iter().find(|(slot, _)| usize::try_from(*slot) == Ok(tap.sampler)).map(|(_, sampler)| sampler).ok_or_else(|| state("標本の取り方の口が無い"))?;
        if let Some(texture) = texture.filter(|texture| matches!(texture.surfaces, Surfaces::Volume(_)))
            && let Some(unfit) = unfit_volume(texture.texels, sampler)
        {
            return Err(match unfit {
                Unfit::Sampler => unsupported(api, D3d11Case::DrawSampler),
                Unfit::Texture => refused(),
            });
        }
        if texture.is_some_and(|texture| matches!(texture.surfaces, Surfaces::Cube(..))) && unfit_reach(sampler).is_some() {
            return Err(unsupported(api, D3d11Case::DrawSampler));
        }
        match unfit(tap.compared, sampler.reduction, texture.map(|texture| texture.texels)) {
            None => {}
            Some(Unfit::Sampler) => return Err(unsupported(api, D3d11Case::DrawSampler)),
            Some(Unfit::Texture) => return Err(refused()),
        }
    }
    Ok((textures, samplers))
}
