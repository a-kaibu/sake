//! 描く先と深さを塗りつぶす方法 (ClearRenderTargetView・ClearUnorderedAccessView・ClearDepthStencilView)。

use crate::guest::Va;
use crate::win::args::{ComObject, Flags, Number, SingleBits};
use super::encode::{color, depth, depth_range, raw};
use super::store;
use super::texel::integral;
use super::unit::unit;
use super::view::{Dimension, Role, View};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::Id;
use crate::win::state;

/// 塗る面を選ぶ旗: 深さとステンシル (D3D11_CLEAR_DEPTH・D3D11_CLEAR_STENCIL)。
const DEPTH: u32 = 1;
/// [`DEPTH`] の次の旗。
const STENCIL: u32 = 2;

/// 見え方 `view` の見る面ごとの、中身の中の先頭と、行の歩幅・行の数・一行の画素の数。
///
/// # 契約
/// - 拒む: 資源か番が無ければ内部の不変条件の違反
/// - 後: 段の面を、3D のテクスチャは奥行き、他は枚の順に並べる。バッファは見える要素の一行で、語の並びとして見えるものは 4 バイトを一画素と数える @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn planes(dxgi: &Dxgi, view: &View) -> Result<Vec<(u32, u32, u32, u32)>, End> {
    let gone = || state("見え方の見る番が無い");
    let resource = dxgi.resource_of(view.resource)?;
    let ((mip, _), (first, count)) = (view.range.mips, view.range.slices);
    if view.dimension == Dimension::Elements {
        let bytes = if view.format == 0 { *resource.desc.last().ok_or_else(gone)? } else { unit(view.format).ok_or_else(gone)?.bytes };
        let (start, row) = first.checked_mul(bytes).zip(count.checked_mul(bytes)).ok_or_else(gone)?;
        return Ok(vec![(start, row, 1, if view.words() { row >> 2 } else { count })]);
    }
    let mut found = Vec::new();
    for at in first..first.saturating_add(count) {
        let (slice, z) = if view.dimension == Dimension::Volume { (0, at) } else { (at, 0) };
        let part = resource.at(mip, slice).ok_or_else(gone)?;
        let start = part.level.slice.checked_mul(z).and_then(|z| part.offset.checked_add(z)).ok_or_else(gone)?;
        let [width, height, _] = part.level.size;
        found.push((start, part.level.row, height, width));
    }
    Ok(found)
}

/// 見え方の見る全ての画素を、覆い `mask` のビットだけ `pixel` にする。
///
/// # 契約
/// - 拒む: 資源か番が無いか、中身へ書けなければ `End`
/// - 後: 覆いが 1 のビットは `pixel`、他は元のまま @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 画素はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, &[(u32, u32, u32, u32)], &[u8], &[u8]) -> Result<(), End>)]
fn fill(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, view: &[(u32, u32, u32, u32)], pixel: &[u8], mask: &[u8]) -> Result<(), End> {
    let whole = mask.iter().all(|bits| *bits == 0xFF);
    for (start, pitch, height, width) in view {
        let row = pixel.repeat(usize::try_from(*width).map_err(|_| state("塗りつぶす幅"))?);
        let len = u32::try_from(row.len()).map_err(|_| state("塗りつぶす幅"))?;
        for y in 0..*height {
            let at = y.checked_mul(*pitch).and_then(|y| start.checked_add(y)).ok_or(state("塗りつぶす行の位置"))?;
            if whole {
                store::write(ctx, id, at, &row)?;
                continue;
            }
            let old = store::read(ctx, id, at, len)?;
            let new: Vec<u8> = old.iter().zip(&row).zip(mask.iter().cycle()).map(|((old, new), mask)| (old & !mask) | (new & mask)).collect();
            store::write(ctx, id, at, &new)?;
        }
    }
    Ok(())
}

/// 塗りつぶす見え方。
struct Canvas {
    /// 見る資源。
    resource: Id,
    /// 形。
    format: u32,
    /// 語の並びとして見えるか。
    words: bool,
    /// 見える面 ([`planes`])。
    planes: Vec<(u32, u32, u32, u32)>,
}

/// 塗りつぶす方法 `api` の、種類 `role` の見え方と四つの語。
///
/// # 契約
/// - 拒む: 文脈と種類の合う見え方でない、読めない番地なら `End`
/// - 後: 見え方の写しと、渡した四つの語 @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (確かめて読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Role, (ComObject, ComObject, Va)) -> Result<(Canvas, [u32; _]), End>)]
fn canvas(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, view, values): (ComObject, ComObject, Va)) -> Result<(Canvas, [u32; 4]), End> {
    ctx.dll().context(api, this.0)?;
    let (_, found) = ctx.dll().view(api, view.0, role)?;
    let canvas = Canvas { resource: found.resource, format: found.format, words: found.words(), planes: planes(ctx.dll(), found)? };
    let values = super::create::words(ctx, api, values.get())?.ok_or(unsupported(api, D3d11Case::BadPointer))?;
    Ok((canvas, values))
}

/// 見え方 `canvas` の全ての画素を `pixel` にする。
///
/// # 契約
/// - 拒む: 画素が無ければ測っていない形で、書けなければ `End`
/// - 後: 見える全ての画素が `pixel` @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 画素はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, &Canvas, Option<Vec<u8>>) -> Result<Reply, End>)]
fn paint(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, canvas: &Canvas, pixel: Option<Vec<u8>>) -> Result<Reply, End> {
    let pixel = pixel.ok_or(unsupported(api, D3d11Case::ClearFormat))?;
    let mask = vec![0xFF; pixel.len()];
    fill(ctx, canvas.resource, &canvas.planes, &pixel, &mask)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::ClearRenderTargetView。
///
/// # 契約
/// - 拒む: 文脈と描く先でない、測っていない形、読めない番地なら `End`
/// - 後: 見える全ての画素が色の値 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn clear_render_target_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearRenderTargetView";
    let (canvas, rgba) = canvas(ctx, API, Role::Target, args)?;
    paint(ctx, API, &canvas, color(canvas.format, rgba))
}

/// ID3D11DeviceContext::ClearUnorderedAccessViewUint。
///
/// # 契約
/// - 拒む: 文脈と順番の無い見え方でない、測っていない形、読めない番地なら `End`
/// - 後: 見える全ての画素の欄が、値の下の桁。構造の並びと生の見え方は全ての語が最初の値 @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn clear_unordered_access_view_uint(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearUnorderedAccessViewUint";
    let (canvas, values) = canvas(ctx, API, Role::Unordered, args)?;
    let [first, ..] = values;
    let pixel = if canvas.words { Some(first.to_le_bytes().to_vec()) } else { raw(canvas.format, values) };
    paint(ctx, API, &canvas, pixel)
}

/// ID3D11DeviceContext::ClearUnorderedAccessViewFloat。
///
/// # 契約
/// - 拒む: 文脈と順番の無い見え方でない、測っていない形、読めない番地なら `End`
/// - 後: 見える全ての画素が色の値。整数の形・構造の並び・生の見え方は何も変えない @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn clear_unordered_access_view_float(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearUnorderedAccessViewFloat";
    let (canvas, rgba) = canvas(ctx, API, Role::Unordered, args)?;
    if canvas.words || integral(canvas.format) {
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, &canvas, color(canvas.format, rgba))
}

/// ID3D11DeviceContext::ClearDepthStencilView。
///
/// # 契約
/// - 拒む: 文脈と深さの見え方でない、書くのを止めた見え方なら `End`
/// - 後: 旗の選んだ深さとステンシルだけが渡した値。0 から 1 の外の深さは、旗がステンシルだけでも何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Flags, SingleBits, Number)) -> Result<Reply, End>)]
pub(super) fn clear_depth_stencil_view(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view, flags, value, stencil): (ComObject, ComObject, Flags, SingleBits, Number)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearDepthStencilView";
    ctx.dll().context(API, this.0)?;
    let (_, found) = ctx.dll().view(API, view.0, Role::Depth)?;
    if found.read_only() {
        return Err(unsupported(API, D3d11Case::ReadOnlyDepth));
    }
    let (resource, format, planes) = (found.resource, found.format, planes(ctx.dll(), found)?);
    if !depth_range(value.0) || flags.0 & (DEPTH | STENCIL) == 0 {
        return Ok(Reply::Return(0));
    }
    let (pixel, mask) = depth(format, flags.0, value.0, stencil.0).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    fill(ctx, resource, &planes, &pixel, &mask)?;
    Ok(Reply::Return(0))
}
