//! 描く先と深さを塗りつぶす方法 (ClearRenderTargetView・ClearUnorderedAccessView・ClearDepthStencilView と、四角の中だけの ClearView)。

use std::rc::Rc;

use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Number, SingleBits};
use sake_raster::texel::encode::{Cleared, color, depth, depth_range, raw};
use super::store::Memory;
use sake_raster::texel::integral;
use sake_d3d11_core::clear::{DEPTH, STENCIL, Sheet, planes, shade, surfaces};
use super::view::View;
use sake_d3d11_core::view::Role;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::paint::{Action, Fill};
use sake::guest::len64;
use sake::win::state;

/// 面 `sheets` を一画素 `pixel` で、覆い `mask` のビットだけ塗りつぶす命令を、資源 `id` の中身へ溜める。`apart` は、面が重ならないか。
///
/// # 契約
/// - 拒む: 面が 16 ビットの高さに収まらないか、中身がゲストのメモリにあれば内部の不変条件の違反
/// - 後: 読むと、面の全ての画素が塗られている @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 資源を借りた後で、中身がゲストのメモリに在ると分かって止まる
///
/// 篩型で絞らない: 位置はどの値でも (資源の外は塗らない)
#[flux_rs::spec(fn(&mut Dxgi, Id, &[Sheet], bool, (Vec<u8>, Vec<u8>)) -> Result<(), End>)]
fn fill(dxgi: &mut Dxgi, id: Id, sheets: &[Sheet], apart: bool, (pixel, mask): (Vec<u8>, Vec<u8>)) -> Result<(), End> {
    let odd = || state("塗りつぶす面");
    let bytes = u32::try_from(pixel.len()).map_err(|_| odd())?;
    let (surfaces, painted) = surfaces(sheets, bytes).ok_or_else(odd)?;
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(odd()) };
    let covers = apart && painted == len64(old.size()) && mask.iter().all(|bits| *bits == 0xFF);
    let painted = Contents::painted(vec![core::mem::take(old)], &[covers], Action::Fill(0, Rc::new(Fill { surfaces, pixel, mask })));
    *old = painted.into_iter().next().ok_or_else(odd)?;
    Ok(())
}

/// 見え方 `view` の見る面。
///
/// # 契約
/// - 拒む: 資源か番が無ければ内部の不変条件の違反
fn seen(dxgi: &Dxgi, view: &View) -> Result<Vec<Sheet>, End> {
    planes(dxgi.resource_of(view.resource)?, view).ok_or(state("見え方の見る番が無い"))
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
    planes: Vec<Sheet>,
}

/// 塗りつぶす方法 `api` の、種類 `role` の見え方と四つの語。
///
/// # 契約
/// - 拒む: 文脈と種類の合う見え方でない、読めない番地なら `End`
/// - 後: 見え方の写しと、渡した四つの語。命令を捨てる文脈なら `None` @test(sake::guests d3d11clears::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (確かめて読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Role, (ComObject, ComObject, Va)) -> Result<Option<(Canvas, [u32; _])>, End>)]
fn canvas(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, view, values): (ComObject, ComObject, Va)) -> Result<Option<(Canvas, [u32; 4])>, End> {
    if ctx.dll().drops(api, this.0)? {
        return Ok(None);
    }
    let (_, found) = ctx.dll().view(api, view.0, role)?;
    let canvas = Canvas { resource: found.resource, format: found.format, words: found.words(), planes: seen(ctx.dll(), found)? };
    let values = super::create::words(ctx, api, values.get())?.ok_or(unsupported(api, D3d11Case::BadPointer))?;
    Ok(Some((canvas, values)))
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
    fill(ctx.dll_mut(), canvas.resource, &canvas.planes, true, (pixel, mask))?;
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
    let Some((canvas, rgba)) = canvas(ctx, API, Role::Target, args)? else { return Ok(Reply::Return(0)) };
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
    let Some((canvas, values)) = canvas(ctx, API, Role::Unordered, args)? else { return Ok(Reply::Return(0)) };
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
    let Some((canvas, rgba)) = canvas(ctx, API, Role::Unordered, args)? else { return Ok(Reply::Return(0)) };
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
    if ctx.dll().drops(API, this.0)? {
        return Ok(Reply::Return(0));
    }
    ctx.dll().context(API, this.0)?;
    let (_, found) = ctx.dll().view(API, view.0, Role::Depth)?;
    if found.read_only() {
        return Err(unsupported(API, D3d11Case::ReadOnlyDepth));
    }
    let (resource, format, planes) = (found.resource, found.format, seen(ctx.dll(), found)?);
    if !depth_range(value.0) || flags.0 & (DEPTH | STENCIL) == 0 {
        return Ok(Reply::Return(0));
    }
    let fresh = depth(format, Cleared { flags: flags.0, depth: value.0, stencil: stencil.0 }).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    fill(ctx.dll_mut(), resource, &planes, true, fresh)?;
    Ok(Reply::Return(0))
}

/// ゲストの D3D11_RECT の `count` 個の並び `rects`。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 左・上・右・下の組の並び @test(sake::guests d3d11rects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Va, Number) -> Result<Vec<[i32; _]>, End>)]
fn read_rects(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, rects: Va, count: Number) -> Result<Vec<[i32; 4]>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let mut found = Vec::new();
    for at in 0..count.0 {
        let place = at.checked_mul(16).and_then(|offset| rects.checked_add(offset)).filter(|_| rects.get() != 0).ok_or_else(bad)?;
        let rect: [u32; 4] = super::create::words(ctx, api, place.get())?.ok_or_else(bad)?;
        found.push(rect.map(u32::cast_signed));
    }
    Ok(found)
}

/// ID3D11DeviceContext1::ClearView — 見え方の四角の中だけを塗る。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、測っていない形、読めない番地なら `End`
/// - 後: 面ごとに、四角の中の画素が色の値。四角の数が 0 なら面の全体。深さは書くのを止めた見え方でも書く。シェーダの見え方は何も変えない @test(sake::guests d3d11rects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va, Number)) -> Result<Reply, End>)]
pub(super) fn clear_view(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view, values, rects, count): (ComObject, ComObject, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext1::ClearView";
    if ctx.dll().drops(API, this.0)? {
        return Ok(Reply::Return(0));
    }
    ctx.dll().context(API, this.0)?;
    let found = ctx.dll().any_view(API, view.0)?;
    let (role, resource, format, words) = (found.role, found.resource, found.format, found.words());
    if role == Role::Shader {
        return Ok(Reply::Return(0));
    }
    let whole = seen(ctx.dll(), found)?;
    let values = super::create::words(ctx, API, values.get())?.ok_or(unsupported(API, D3d11Case::BadPointer))?;
    let fresh = shade(role, format, words, values).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    let rects = read_rects(ctx, API, rects, count)?;
    if rects.is_empty() {
        fill(ctx.dll_mut(), resource, &whole, true, fresh)?;
        return Ok(Reply::Return(0));
    }
    let bytes = u32::try_from(fresh.0.len()).map_err(|_| state("画素のバイト数"))?;
    let cut: Vec<Sheet> = whole.iter().flat_map(|sheet| rects.iter().filter_map(|rect| sheet.cut(bytes, *rect))).collect();
    if !cut.is_empty() {
        fill(ctx.dll_mut(), resource, &cut, false, fresh)?;
    }
    Ok(Reply::Return(0))
}
