//! 描く範囲・切り抜き・混ぜ方・深さの試し方を文脈に渡し、尋ねる方法。

use super::bind::{Slot, attach, hand};
use super::states::Class;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::{Id, put};
use crate::win::state;

/// 描く範囲の数の上限 (D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE)。
const MOST: u32 = 16;
/// 1.0。
const ONE: u32 = 0x3F80_0000;
/// 測った位置と寸法の大きさの上限 (float の 32769)。
const FARTHEST: f32 = 32769.0;

/// 描く範囲 (左・上・幅・高さ・最小と最大の深さの float) を受けるか。
///
/// # 契約
/// - 拒む: 数でない語を除く、測っていない大きさの位置か寸法は `None`
/// - 後: 幅と高さが 0 以上で、深さが 0 から 1 の中の昇順なら真。数でない語は偽 @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(d3d11_viewports)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; _]) -> Option<bool>)]
pub(super) fn viewport(words: [u32; 6]) -> Option<bool> {
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    if words.iter().any(|word| f32::from_bits(*word).is_nan()) {
        return Some(false);
    }
    if [left, top, width, height].iter().any(|edge| edge.abs() > FARTHEST) {
        return None;
    }
    Some(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= f32::from_bits(ONE))
}

/// 切り抜き (左・上・右・下の語) を受けるか。
///
/// # 契約
/// - 後: 右が左以上で下が上以上なら真 @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(d3d11_scissors)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; _]) -> bool)]
pub(super) const fn scissor([left, top, right, bottom]: [u32; 4]) -> bool {
    left.cast_signed() <= right.cast_signed() && top.cast_signed() <= bottom.cast_signed()
}

/// ゲストの `N` 語ずつの並びを `count` 個読む。
///
/// # 契約
/// - 拒む: 16 より多いか、読めない番地なら `End`
/// - 後: 並びの順の値 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Vec<[u32; N]>, End>)]
fn list<const N: usize>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, count: u32, at: u32) -> Result<Vec<[u32; N]>, End> {
    if count > MOST {
        return Err(unsupported(api, D3d11Case::ViewportCount));
    }
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let step = u32::try_from(N).ok().and_then(|words| words.checked_mul(4)).ok_or_else(bad)?;
    let mut all = Vec::new();
    for index in 0..count {
        let place = index.checked_mul(step).and_then(|offset| at.checked_add(offset)).ok_or_else(bad)?;
        all.push(abi::read_value(ctx.process(), ctx.env(), Va::new(place)).or_unsupported(api, D3d11Case::BadPointer)?);
    }
    Ok(all)
}

/// 並び `known` を、ゲストの数 `many` と出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: 読み書きできない番地なら `End`
/// - 後: 出力先が NULL なら今の数、他は渡された数だけ (足りない所は 0) を書き、数の番地には今の数との小さい方を書く @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, &[[u32; N]], (u32, u32)) -> Result<Reply, End>)]
fn report<const N: usize>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, known: &[[u32; N]], (many, out): (u32, u32)) -> Result<Reply, End> {
    let count = u32::try_from(known.len()).map_err(|_| state("描く範囲の数"))?;
    if out == 0 {
        put(ctx, api, many, &count.to_le_bytes())?;
        return Ok(Reply::Return(0));
    }
    let asked: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(many)).or_unsupported(api, D3d11Case::BadPointer)?;
    if asked > MOST {
        return Err(unsupported(api, D3d11Case::ViewportCount));
    }
    let rows = known.iter().copied().chain(core::iter::repeat([0; N]));
    let bytes: Vec<u8> = (0..asked).zip(rows).flat_map(|(_, row)| row).flat_map(u32::to_le_bytes).collect();
    put(ctx, api, out, &bytes)?;
    put(ctx, api, many, &asked.min(count).to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSSetViewports。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い範囲、測っていない大きさ、読めない番地なら `End`
/// - 後: 全ての範囲が正しければ渡した並びになり、一つでも誤れば何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_set_viewports(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, at): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSSetViewports";
    let context = ctx.dll().context(API, this)?;
    let new = list(ctx, API, count, at)?;
    let checked: Option<Vec<bool>> = new.iter().map(|words| viewport(*words)).collect();
    let checked = checked.ok_or(unsupported(API, D3d11Case::FarViewport))?;
    if checked.iter().all(|sound| *sound) {
        ctx.dll_mut().pipeline_mut(context)?.viewports = new;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSGetViewports。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い範囲、読み書きできない番地なら `End`
/// - 後: 出力先が NULL なら今の数、他は今の範囲を渡された数だけ (足りない所は 0) 書く @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_get_viewports(ctx: &mut Ctx<'_, '_, Dxgi>, (this, many, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSGetViewports";
    let context = ctx.dll().context(API, this)?;
    let known = ctx.dll().pipeline(context)?.viewports.clone();
    report(ctx, API, &known, (many, out))
}

/// ID3D11DeviceContext::RSSetScissorRects。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い矩形、読めない番地なら `End`
/// - 後: 全ての矩形が正しければ渡した並びになり、一つでも逆さなら何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_set_scissor_rects(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, at): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSSetScissorRects";
    let context = ctx.dll().context(API, this)?;
    let new = list(ctx, API, count, at)?;
    if new.iter().all(|rect| scissor(*rect)) {
        ctx.dll_mut().pipeline_mut(context)?.scissors = new;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSGetScissorRects。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い矩形、読み書きできない番地なら `End`
/// - 後: 出力先が NULL なら今の数、他は今の矩形を渡された数だけ (足りない所は 0) 書く @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_get_scissor_rects(ctx: &mut Ctx<'_, '_, Dxgi>, (this, many, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSGetScissorRects";
    let context = ctx.dll().context(API, this)?;
    let known = ctx.dll().pipeline(context)?.scissors.clone();
    report(ctx, API, &known, (many, out))
}

/// 面 `this` の、種類 `class` の状態 (NULL は空)。
///
/// # 契約
/// - 拒む: NULL でも種類の合う状態でもなければ `End`
/// - 後: 状態の番号
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Dxgi, &str, u32, Class) -> Result<Option<Id>, End>)]
pub(super) fn chosen(dxgi: &Dxgi, api: &'static str, this: u32, class: Class) -> Result<Option<Id>, End> {
    if this == 0 {
        return Ok(None);
    }
    let id = dxgi.id(api, this)?;
    if dxgi.state_of(id, class).is_some() { Ok(Some(id)) } else { Err(unsupported(api, D3d11Case::NotState)) }
}

/// ID3D11DeviceContext::OMSetBlendState。
///
/// # 契約
/// - 拒む: 文脈と混ぜ方の状態でないか、読めない番地なら `End`
/// - 後: 混ぜ方の状態 (NULL なら空)・混ぜる係数 (NULL なら全て 1)・標本の覆いが渡した値 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn om_set_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetBlendState";
    let context = ctx.dll().context(API, this)?;
    let new = chosen(ctx.dll(), API, blend, Class::Blend)?;
    let factor = super::create::words(ctx, API, factor)?.unwrap_or([ONE; 4]);
    let pipeline = ctx.dll_mut().pipeline_mut(context)?;
    (pipeline.factor, pipeline.mask) = (factor, mask);
    attach(ctx, context, Slot::Blend, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMGetBlendState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 混ぜ方の状態 (参照を一つ増やす) か NULL・混ぜる係数・標本の覆いを書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn om_get_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetBlendState";
    let context = ctx.dll().context(API, this)?;
    hand(ctx, API, context, Slot::Blend, blend)?;
    let pipeline = ctx.dll().pipeline(context)?;
    let (known, covered) = (pipeline.factor, pipeline.mask);
    if factor != 0 {
        let bytes: Vec<u8> = known.into_iter().flat_map(u32::to_le_bytes).collect();
        put(ctx, API, factor, &bytes)?;
    }
    if mask != 0 {
        put(ctx, API, mask, &covered.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMSetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈と深さの状態でなければ `End`
/// - 後: 深さの状態 (NULL なら空) と、下の 8 ビットのステンシルの基準が渡した値 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn om_set_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetDepthStencilState";
    let context = ctx.dll().context(API, this)?;
    let new = chosen(ctx.dll(), API, depth, Class::Depth)?;
    ctx.dll_mut().pipeline_mut(context)?.reference = reference & 0xFF;
    attach(ctx, context, Slot::DepthState, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMGetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 深さの状態 (参照を一つ増やす) か NULL と、ステンシルの基準を書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn om_get_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetDepthStencilState";
    let context = ctx.dll().context(API, this)?;
    hand(ctx, API, context, Slot::DepthState, depth)?;
    if reference != 0 {
        let known = ctx.dll().pipeline(context)?.reference;
        put(ctx, API, reference, &known.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSSetState。
///
/// # 契約
/// - 拒む: 文脈と塗り方の状態でなければ `End`
/// - 後: 塗り方がその状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_set_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, raster): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSSetState";
    let context = ctx.dll().context(API, this)?;
    let new = chosen(ctx.dll(), API, raster, Class::Raster)?;
    attach(ctx, context, Slot::Raster, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSGetState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 塗り方の状態 (参照を一つ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn rs_get_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSGetState";
    let context = ctx.dll().context(API, this)?;
    hand(ctx, API, context, Slot::Raster, out)?;
    Ok(Reply::Return(0))
}
