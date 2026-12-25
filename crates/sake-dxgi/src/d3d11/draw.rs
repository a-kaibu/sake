//! 三角形を描く方法 (Draw・DrawIndexed)。文脈に結び付けた物を [`paint::Draw`](sake_raster::shading::paint::Draw) に写し、描く先の中身へ溜める。

use std::ops::Range;
use std::rc::Rc;

use super::bind::{Pipeline, Slot};
use sake_d3d11_core::dxbc::Stage;
use super::resource::Resource;
use super::states::State;
use sake_d3d11_core::states::Class;
use super::store::{self, Memory};
use super::view::View;
use sake_d3d11_core::view::Dimension;
use super::Kind as Child;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Index, Offset};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Id, Kind};
use sake_raster::fixed3d::Block;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::mesh::{Cull, Viewport};
use sake_raster::shading::output::{Compare, Depths, Join, Keep, Merge, Mix, Side, Stencil, Test, Weight};
use sake_raster::shading::math::short;
use sake_raster::texel::encode::SIGN;
use sake_raster::shading::paint::{self, Action, Element, Field, Pixels, Stream, Slab};
use sake_raster::shading::program::Recipe;
use sake_raster::shading::texture::{Reach, Sampler, Texels, Texture};
use sake_raster::single::trunc_i32;
use sake::win::state;

/// 一つの定数 (四つの語) のバイト数。
const CONSTANT: u32 = 16;
/// 一つの描く命令の、使う頂点の番号の幅の限り。
const MOST_VERTICES: u32 = 1 << 20;

/// 描く頂点の選び方。
#[derive(Clone, Copy, Debug)]
enum Order {
    /// 並んだ頂点の最初。
    Run(u32),
    /// 番号のバッファの中の最初と、番号に足す値。
    Listed(u32, u32),
}

/// 頂点シェーダと頂点の並び。
type Shaped = (Vec<Element>, Vec<Stream>, Vec<u32>);

/// 番ごとの置き場所の、描く面。
///
/// # 契約
/// - 拒む: 番が無いか、幅か高さが 16 ビットに収まらなければ `None`
/// - 後: 番の先頭と行の歩幅と大きさ @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番はどの値でも (外は拒む)
#[flux_rs::spec(fn(&Resource, u32, u32) -> Option<Slab>)]
fn surface(resource: &Resource, mip: u32, slice: u32) -> Option<Slab> {
    let part = resource.at(mip, slice)?;
    let [width, height, _] = part.level.size;
    Some(Slab {
        offset: usize::try_from(part.offset).ok()?,
        row: usize::try_from(part.level.row).ok()?,
        width: u16::try_from(width).ok()?,
        height: u16::try_from(height).ok()?,
    })
}

/// 溜めた描く命令を持てる、資源の中身。
///
/// # 契約
/// - 拒む: 資源でないか、中身がゲストのメモリにあれば `End`
/// - 後: 今の中身の写し (分け持つだけ)
#[flux_rs::spec(fn(&Dxgi, &str, Id) -> Result<Contents, End>)]
fn held(dxgi: &Dxgi, api: &'static str, id: Id) -> Result<Contents, End> {
    match &dxgi.resource_of(id)?.memory {
        Memory::Host(contents) => Ok(contents.clone()),
        Memory::Guest(_) => Err(unsupported(api, D3d11Case::DrawTarget)),
    }
}

/// 番 `slot` の資源の、塗る面と形。
///
/// # 契約
/// - 拒む: 一枚の 2D の、標本が一つの見え方でなければ `End`
/// - 後: 結び付いた見え方の資源・面・形の番号。結び付いていなければ `None` @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形の番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline, Slot) -> Result<Option<(Id, Slab, u32)>, End>)]
fn target(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline, slot: Slot) -> Result<Option<(Id, Slab, u32)>, End> {
    let Some(id) = pipeline.at(slot) else { return Ok(None) };
    let View { resource: id, format, dimension, range, .. } = *dxgi.view_of(id).ok_or(state("描く先の見え方が無い"))?;
    let resource = dxgi.resource_of(id)?;
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    if resource.samples != 1 || dimension != Dimension::Plane || range.slices.1 != 1 {
        return Err(refused());
    }
    Ok(Some((id, surface(resource, range.mips.0, range.slices.0).ok_or_else(refused)?, format)))
}

/// 口 `slot` に結び付いた、種類 `class` の状態の語。
///
/// # 契約
/// - 拒む: 結び付いていなければ `None`
/// - 後: 状態の説明の語 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &Pipeline, Slot, Class) -> Option<&[u32]>)]
fn words<'a>(dxgi: &'a Dxgi, pipeline: &Pipeline, slot: Slot, class: Class) -> Option<&'a [u32]> {
    dxgi.state_of(pipeline.at(slot)?, class).map(|State { desc, .. }| desc.as_slice())
}

/// 段 `stage` に結び付いたシェーダの命令。
///
/// # 契約
/// - 拒む: シェーダが無いか、命令が読めなければ `End`
/// - 後: 読んだ命令 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline, Stage) -> Result<Rc<Recipe>, End>)]
fn code(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline, stage: Stage) -> Result<Rc<Recipe>, End> {
    let id = pipeline.at(Slot::Shader(stage)).ok_or(unsupported(api, D3d11Case::DrawStages))?;
    let Kind::Child(Child::Shader(shader)) = &dxgi.object(id)?.kind else { return Err(state("段に結び付いたシェーダ")) };
    shader.code.as_ref().map(Rc::clone).ok_or(unsupported(api, D3d11Case::ShaderCode))
}

/// 語 `words` の `at` 番目。
///
/// # 契約
/// - 後: 外は 0
///
/// 篩型で絞らない: 番号はどの値でも (外は 0)
#[flux_rs::spec(fn(&[u32], usize) -> u32)]
fn word(words: &[u32], at: usize) -> u32 {
    words.get(at).copied().unwrap_or(0)
}

/// 混ぜる状態の語と、文脈の係数と標本の覆いから、描く先への書き方。
///
/// # 契約
/// - 拒む: 覆いへのアルファと論理の演算と、二つ目の色の係数なら `None`
/// - 後: 状態が無ければ混ぜずに全ての要素を書く。標本の覆いの 0 番が 0 なら何も書かない @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Option<&[u32]>, [u32; _], u32) -> Option<Merge>)]
fn merge(words: Option<&[u32]>, factor: [u32; 4], samples: u32) -> Option<Merge> {
    let factor = factor.map(f32::from_bits);
    if samples & 1 == 0 {
        return Some(Merge { mixes: None, factor, mask: [false; 4] });
    }
    let Some(words) = words else { return Some(Merge { mixes: None, factor, mask: [true; 4] }) };
    let at = |at: usize| word(words, at);
    if at(0) != 0 || at(3) != 0 {
        return None;
    }
    let mix = |first: usize| {
        Some(Mix { source: Weight::of(at(first))?, target: Weight::of(at(first.checked_add(1)?))?, join: Join::of(at(first.checked_add(2)?))? })
    };
    let mixes = if at(2) == 0 { None } else { Some([mix(4)?, mix(7)?]) };
    Some(Merge { mixes, factor, mask: [1, 2, 4, 8].map(|bit| at(11) & bit != 0) })
}

/// 深さとステンシルの状態の語と基準の値から、試し方。
///
/// # 契約
/// - 拒む: 無い番号の比べ方か書き方なら `None`
/// - 後: 状態が無ければ、小さい深さだけを描いて書く @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Option<&[u32]>, u32, Depths) -> Option<Test>)]
fn test(words: Option<&[u32]>, reference: u32, depths: Depths) -> Option<Test> {
    let Some(words) = words else { return Some(Test { depth: Some((Compare::Less, true)), stencil: None, depths }) };
    let at = |at: usize| word(words, at);
    let byte = |word: u32| u8::try_from(word & 0xFF).ok();
    let side = |first: usize| {
        let keep = |more: usize| Keep::of(at(first.checked_add(more)?));
        Some(Side { fail: keep(0)?, behind: keep(1)?, pass: keep(2)?, compare: Compare::of(at(first.checked_add(3)?))? })
    };
    Some(Test {
        depth: if at(0) == 0 { None } else { Some((Compare::of(at(2))?, at(1) != 0)) },
        stencil: if at(3) == 0 { None } else { Some(Stencil { masks: [byte(at(4))?, byte(at(4) >> 8)?], reference: byte(reference)?, sides: [side(5)?, side(9)?] }) },
        depths,
    })
}

/// 標本の取り方の状態の語から、取り方。
///
/// # 契約
/// - 拒む: 比べる取り方・小さい値か大きい値を選ぶ取り方・傾いた面の取り方なら `None`
/// - 後: 状態が無ければ、線形で端のテクセルに止める @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Option<&[u32]>) -> Option<Sampler>)]
fn sampler(words: Option<&[u32]>) -> Option<Sampler> {
    let Some(words) = words else {
        return Some(Sampler { blends: [true; 3], reach: [Reach::Clamp; 2], bias: 0.0, range: [f32::MIN, f32::MAX], border: [0.0; 4] });
    };
    let at = |at: usize| word(words, at);
    let real = |place: usize| f32::from_bits(at(place));
    if !matches!(at(0), 0 | 1 | 0x10 | 0x14 | 0x15) {
        return None;
    }
    Some(Sampler {
        blends: [0x10, 4, 1].map(|bit| at(0) & bit != 0),
        reach: [Reach::of(at(1))?, Reach::of(at(2))?],
        bias: real(4),
        range: [real(11), real(12)],
        border: [7, 8, 9, 10].map(real),
    })
}

/// 描く範囲の語の写し。
///
/// # 契約
/// - 拒む: 画素の間から始まるか終わる範囲なら `None`
/// - 後: 語の単精度の値の範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも ([`super::raster::viewport`] が確かめている)
#[flux_rs::spec(fn([u32; _]) -> Option<Viewport>)]
fn viewport(words: [u32; 6]) -> Option<Viewport> {
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    [left, top, width, height].iter().all(|edge| edge.fract() == 0.0).then_some(Viewport { corner: [left, top], size: [width, height], depths: [near, far] })
}

/// 描いてよい列と行: 描く範囲・切り抜き・描く先の重なり。
///
/// # 契約
/// - 後: 三つの全てに入る画素だけの範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切り抜きの語はどの値でも (重なりが無ければ空の範囲)
#[flux_rs::spec(fn(&Viewport, Option<[u32; _]>, &Slab) -> [Range<u16>; _])]
fn bounds(view: &Viewport, scissor: Option<[u32; 4]>, surface: &Slab) -> [Range<u16>; 2] {
    let ([left, top], [width, height]) = (view.corner.map(trunc_i32), view.size.map(trunc_i32));
    let [first_x, first_y, end_x, end_y] = scissor.map_or([0, 0, i32::MAX, i32::MAX], |scissor| scissor.map(u32::cast_signed));
    let span = |start: i32, len: i32, first: i32, end: i32, most: u16| {
        let kept = |at: i32| short(i64::from(at)).min(most);
        let start = kept(start.max(first))..kept(start.saturating_add(len).min(end));
        start.start..start.end.max(start.start)
    };
    [span(left, width, first_x, end_x, surface.width), span(top, height, first_y, end_y, surface.height)]
}

/// 形 `format` の描く先の画素の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Pixels>)]
const fn pixels(format: u32) -> Option<Pixels> {
    Some(match format {
        0x02 => Pixels::Singles,
        0x0A => Pixels::Halves,
        0x1C => Pixels::Rgba,
        0x29 => Pixels::Single,
        0x57 => Pixels::Bgra,
        _ => return None,
    })
}

/// 形 `format` のテクスチャのテクセルの並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Texels>)]
const fn texels(format: u32) -> Option<Texels> {
    Some(match format {
        0x1C => Texels::Rgba,
        0x29 => Texels::Single,
        0x38 => Texels::Word,
        0x41 => Texels::Alpha,
        0x47 => Texels::Packed(Block::Cut),
        0x4A => Texels::Packed(Block::Listed),
        0x4D => Texels::Packed(Block::Mixed),
        0x57 => Texels::Bgra,
        _ => return None,
    })
}

/// 形 `format` の深さの面の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11half::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Depths>)]
const fn depths(format: u32) -> Option<Depths> {
    Some(match format {
        0x14 => Depths::Single,
        0x37 => Depths::Short,
        _ => return None,
    })
}

/// 資源 `id` の `offset` からの、中身の終わりまでの `len` バイト以内。
///
/// # 契約
/// - 拒む: 資源でないか、読めなければ `End`
/// - 後: 中身の外の分だけ短い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (外は読まない)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32) -> Result<Vec<u8>, End>)]
fn part(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    let whole = ctx.dll().resource_of(id)?.levels.first().map_or(0, |level| level.slice);
    let len = whole.saturating_sub(offset).min(len);
    if len == 0 { Ok(Vec::new()) } else { store::read(ctx, id, offset, len) }
}

/// 段 `stage` の命令の読む、定数のバッファの中身。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 口ごとの、命令の宣言した数までの定数。結び付いていない口と、見せる範囲の外は無い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Stage, Rc<Recipe>) -> Result<paint::Program, End>)]
fn program(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, stage: Stage, code: Rc<Recipe>) -> Result<paint::Program, End> {
    let mut constants = Vec::new();
    for (slot, count) in code.constants() {
        let pipeline = ctx.dll().pipeline(context)?;
        let mut words = Vec::new();
        if let Some(id) = pipeline.at(Slot::Constants(stage, slot)) {
            let [first, shown] = pipeline.ranges.get(&(stage, slot)).copied().unwrap_or([0, u32::MAX]);
            let bytes = part(ctx, id, first.saturating_mul(CONSTANT), count.min(shown).saturating_mul(CONSTANT))?;
            for constant in bytes.as_chunks::<4>().0.as_chunks::<4>().0 {
                words.push(constant.map(u32::from_le_bytes));
            }
        }
        constants.push((slot, words));
    }
    Ok(paint::Program::new(code, constants))
}

/// 画素シェーダの読むテクスチャと取り方。
///
/// # 契約
/// - 拒む: 2D でない資源、答えを確かめていない形か取り方なら `End`
/// - 後: 口ごとのテクスチャと取り方。結び付いていない資源は `None` @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 口と番号はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, &Recipe) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End>)]
fn sheets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, code: &Recipe) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End> {
    let refused = || unsupported(api, D3d11Case::DrawTexture);
    let (mut textures, mut samplers) = (Vec::new(), Vec::new());
    for &slot in code.views() {
        let dxgi = ctx.dll();
        let Some(id) = dxgi.pipeline(context)?.at(Slot::Resource(Stage::Pixel, slot)) else { continue };
        let view = dxgi.view_of(id).ok_or(state("資源の口の見え方が無い"))?;
        let ((first, count), (slice, slices)) = (view.range.mips, view.range.slices);
        let resource = dxgi.resource_of(view.resource)?;
        let texels = texels(view.format).filter(|_| view.dimension == Dimension::Plane && slices == 1 && resource.samples == 1).ok_or_else(refused)?;
        let mut levels = Vec::new();
        for mip in first..first.saturating_add(count) {
            levels.push(surface(resource, mip, slice).ok_or_else(refused)?);
        }
        let memory = store::contents(ctx, view.resource)?;
        textures.push((slot, Texture { memory, texels, levels }));
    }
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    for &slot in code.samplers() {
        samplers.push((slot, sampler(words(dxgi, pipeline, Slot::Sampler(Stage::Pixel, slot), Class::Sampler)).ok_or(unsupported(api, D3d11Case::DrawSampler))?));
    }
    Ok((textures, samplers))
}

/// 描く頂点の、番号 (足す値を足した後の、列の始まりから) と、列の始まりの番号。
///
/// # 契約
/// - 拒む: 三角形の並びでないつなぎ方・測っていない番号の形か幅なら `End`
/// - 後: 三つずつ三角形になる番号。帯の奇数番目の三角形は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, u32, Order) -> Result<(Vec<u32>, u32), End>)]
fn indices(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, count: u32, order: Order) -> Result<(Vec<u32>, u32), End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if count > MOST_VERTICES {
        return Err(refused());
    }
    let pipeline = ctx.dll().pipeline(context)?;
    let topology = pipeline.topology;
    let mut listed: Vec<u32> = Vec::new();
    match order {
        Order::Run(first) => listed.extend((0..count).map(|at| first.wrapping_add(at))),
        Order::Listed(first, more) => {
            let [format, offset] = pipeline.index;
            let id = pipeline.at(Slot::Index).ok_or_else(refused)?;
            let size = match format {
                0x2A => 4u32,
                0x39 => 2,
                _ => return Err(refused()),
            };
            let bytes = part(ctx, id, offset.saturating_add(first.saturating_mul(size)), count.saturating_mul(size))?;
            if size == 4 {
                listed.extend(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)));
            } else {
                listed.extend(bytes.as_chunks::<2>().0.iter().map(|word| u32::from(u16::from_le_bytes(*word))));
            }
            listed.resize(usize::try_from(count).map_err(|_| refused())?, 0);
            for index in &mut listed {
                *index = index.wrapping_add(more);
            }
        }
    }
    let listed = match topology {
        4 => {
            listed.truncate(listed.as_chunks::<3>().0.as_flattened().len());
            listed
        }
        5 if matches!(order, Order::Run(_)) => {
            let turned = |(at, corners): (usize, &[u32])| match *corners {
                [a, b, c] if at.is_multiple_of(2) => [a, b, c],
                [a, b, c] => [a, c, b],
                _ => [0; 3],
            };
            listed.windows(3).enumerate().flat_map(turned).collect()
        }
        _ => return Err(refused()),
    };
    let first = listed.iter().copied().min().unwrap_or(0);
    if listed.iter().any(|index| index.saturating_sub(first) >= MOST_VERTICES) {
        return Err(refused());
    }
    Ok((listed.into_iter().map(|index| index.wrapping_sub(first)).collect(), first))
}

/// 頂点シェーダの読む頂点の要素と、番号の使う頂点のバイト。
///
/// # 契約
/// - 拒む: 頂点の並びが無いのに入力がある・実体ごとの要素・答えを確かめていない形なら `End`
/// - 後: 要素と、口ごとのバイトの列。結び付いていない口は 0 を読む @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (バッファの外は読まない)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, &Recipe, (Vec<u32>, u32)) -> Result<Shaped, End>)]
fn vertices(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, code: &Recipe, (indices, first): (Vec<u32>, u32)) -> Result<Shaped, End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if !code.fed() {
        return Ok((Vec::new(), Vec::new(), indices));
    }
    let dxgi = ctx.dll();
    let layout = dxgi.pipeline(context)?.at(Slot::Layout).ok_or_else(refused)?;
    let Kind::Child(Child::Layout(places)) = &dxgi.object(layout)?.kind else { return Err(state("結び付いた頂点の並び")) };
    let places = Rc::clone(places);
    let count = indices.iter().max().map_or(0, |most| most.saturating_add(1));
    let (mut elements, mut streams, mut slots): (Vec<Element>, Vec<Stream>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new());
    for place in places.iter() {
        let field = match (place.format, place.class) {
            (0x02, 0) => Field::Singles(4),
            (0x06, 0) => Field::Singles(3),
            (0x10, 0) => Field::Singles(2),
            (0x29, 0) => Field::Singles(1),
            (0x1C, 0) => Field::Bytes,
            _ => return Err(refused()),
        };
        let stream = if let Some(stream) = slots.iter().position(|slot| *slot == place.slot) {
            stream
        } else {
            let pipeline = ctx.dll().pipeline(context)?;
            let [stride, offset] = pipeline.vertices.get(&place.slot).copied().unwrap_or([0; 2]);
            let bytes = match pipeline.at(Slot::Vertex(place.slot)) {
                Some(id) => part(ctx, id, offset.saturating_add(first.saturating_mul(stride)), count.saturating_mul(stride).max(stride))?,
                None => Vec::new(),
            };
            if stride == 0 {
                return Err(refused());
            }
            slots.push(place.slot);
            streams.push(Stream { bytes, stride: usize::try_from(stride).map_err(|_| refused())? });
            streams.len().saturating_sub(1)
        };
        elements.push(Element { register: place.register, stream, offset: usize::try_from(place.offset).map_err(|_| refused())?, field });
    }
    Ok((elements, streams, indices))
}

/// 結び付けた物で三角形を描く。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 描く先の中身は、前の中身に描く命令を溜めたもの。頂点が無ければ何も変わらない @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32, Order) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, count: u32, order: Order) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this)?;
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    let stages = [Stage::Hull, Stage::Domain, Stage::Geometry].iter().any(|stage| pipeline.at(Slot::Shader(*stage)).is_some());
    if stages || !pipeline.counting.is_empty() || pipeline.at(Slot::Condition).is_some() || pipeline.at(Slot::Stream(0)).is_some() {
        return Err(unsupported(api, D3d11Case::DrawStages));
    }
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    if pipeline.several_outputs() {
        return Err(refused());
    }
    let (color_id, surface, format) = target(dxgi, api, pipeline, Slot::Target(0))?.ok_or_else(refused)?;
    let deep = target(dxgi, api, pipeline, Slot::Depth)?;
    let depths = match deep {
        None => Depths::Single,
        Some((_, _, format)) => depths(format).ok_or_else(refused)?,
    };
    let pixels = pixels(format).ok_or_else(refused)?;
    let unknown = || unsupported(api, D3d11Case::DrawState);
    let merge = merge(words(dxgi, pipeline, Slot::Blend, Class::Blend), pipeline.factor, pipeline.mask).ok_or_else(unknown)?;
    if merge.mixes.is_some() && matches!(pixels, Pixels::Singles | Pixels::Single | Pixels::Halves) {
        return Err(unknown());
    }
    let test = test(words(dxgi, pipeline, Slot::DepthState, Class::Depth), pipeline.reference, depths).ok_or_else(unknown)?;
    let raster = words(dxgi, pipeline, Slot::Raster, Class::Raster).unwrap_or(&[3, 3, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
    let at = |at: usize| word(raster, at);
    // 標本が一つの描く先では、多重標本の印 (語 8) は線の描き方だけを変える。傾きの偏りの -0.0 は 0 と同じ。
    if at(0) != 3 || at(3) != 0 || at(5) & !SIGN != 0 || at(9) != 0 {
        return Err(unknown());
    }
    let counter = at(2) != 0;
    let cull = match (at(1), counter) {
        (1, _) => Cull::None,
        (2, false) | (3, true) => Cull::Clockwise,
        _ => Cull::Counter,
    };
    let clips = at(6) != 0;
    let view = pipeline.viewports.first().and_then(|words| viewport(*words)).ok_or_else(unknown)?;
    let scissor = (at(7) != 0).then(|| pipeline.scissors.first().copied().unwrap_or([0; 4]));
    let bounds = bounds(&view, scissor, &surface);
    let (vertex, pixel) = (code(dxgi, api, pipeline, Stage::Vertex)?, code(dxgi, api, pipeline, Stage::Pixel)?);
    if !vertex.views().is_empty() {
        return Err(unsupported(api, D3d11Case::DrawTexture));
    }
    let alone = dxgi.resource_of(color_id)?.subs() == 1;
    let mut targets = vec![held(dxgi, api, color_id)?];
    if let Some((id, _, _)) = deep {
        targets.push(held(dxgi, api, id)?);
    }
    let indices = indices(ctx, api, context, count, order)?;
    if indices.0.is_empty() || bounds.iter().any(Range::is_empty) {
        return Ok(Reply::Return(0));
    }
    let (elements, streams, indices) = vertices(ctx, api, context, &vertex, indices)?;
    let (textures, samplers) = sheets(ctx, api, context, &pixel)?;
    let action = paint::Draw {
        vertex: program(ctx, context, Stage::Vertex, vertex)?,
        pixel: program(ctx, context, Stage::Pixel, pixel)?,
        textures, samplers, elements, streams, indices, view, bounds, cull, counter, clips,
        color: (surface, pixels),
        merge,
        deep: deep.map(|(_, surface, _)| (surface, test)),
    };
    let covers = [alone && action.covers(), false];
    // 描く先を先に手放すと、同じ描く先への次の命令は同じ列に続く。
    let ids: Vec<Id> = core::iter::once(color_id).chain(deep.map(|(id, _, _)| id)).collect();
    for id in &ids {
        store::replace(ctx.dll_mut(), *id, Contents::default())?;
    }
    for (id, contents) in ids.into_iter().zip(Contents::painted(targets, &covers, Action::Draw(Rc::new(action)))) {
        store::replace(ctx.dll_mut(), id, contents)?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::Draw。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 並んだ頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index)) -> Result<Reply, End>)]
pub(super) fn draw_vertices(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first): (ComObject, DataLength, Index)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::Draw", this.0, count.0, Order::Run(first.0))
}

/// ID3D11DeviceContext::DrawIndexed。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 番号のバッファの頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index, Offset)) -> Result<Reply, End>)]
pub(super) fn draw_indexed(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first, more): (ComObject, DataLength, Index, Offset)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::DrawIndexed", this.0, count.0, Order::Listed(first.0, more.0))
}
