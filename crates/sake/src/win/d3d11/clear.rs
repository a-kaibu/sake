//! 描く先と深さを塗りつぶす方法 (ClearRenderTargetView・ClearDepthStencilView)。

use std::rc::Rc;

use super::encode::{color, depth, depth_range};
use super::store::Memory;
use super::unit::unit;
use super::view::{Dimension, Role, View};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::Id;
use crate::win::shading::contents::Contents;
use crate::win::shading::paint::{Action, Fill, Slab};
use crate::win::state;

/// 塗る面を選ぶ旗: 深さとステンシル (D3D11_CLEAR_DEPTH・D3D11_CLEAR_STENCIL)。
const DEPTH: u32 = 1;
/// [`DEPTH`] の次の旗。
const STENCIL: u32 = 2;
/// 面の一行の画素の上限 ([`Slab::width`] に収まる数)。
const WIDEST: u32 = 0xFFFF;

/// 見え方 `view` の見る面ごとの、中身の中の先頭と、行の歩幅・行の数・一行の画素の数。
///
/// # 契約
/// - 拒む: 資源か番が無ければ内部の不変条件の違反
/// - 後: 段の面を、3D のテクスチャは奥行き、他は枚の順に並べる。バッファは見える要素を、[`WIDEST`] 個までの行に分けて並べる @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Dxgi, &View) -> Result<Vec<(u32, u32, u32, u32)>, End>)]
fn planes(dxgi: &Dxgi, view: &View) -> Result<Vec<(u32, u32, u32, u32)>, End> {
    let gone = || state("見え方の見る番が無い");
    let resource = dxgi.resource_of(view.resource)?;
    let ((mip, _), (first, count)) = (view.range.mips, view.range.slices);
    if view.dimension == Dimension::Elements {
        let bytes = unit(view.format).ok_or_else(gone)?.bytes;
        let mut rows = Vec::new();
        let (mut at, end) = (first, first.checked_add(count).ok_or_else(gone)?);
        while at < end {
            let wide = end.saturating_sub(at).min(WIDEST);
            let (start, row) = at.checked_mul(bytes).zip(wide.checked_mul(bytes)).ok_or_else(gone)?;
            rows.push((start, row, 1, wide));
            at = at.checked_add(wide).ok_or_else(gone)?;
        }
        return Ok(rows);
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

/// 面 `view` を一画素 `pixel` で、覆い `mask` のビットだけ塗りつぶす命令を、資源 `id` の中身へ溜める。
///
/// # 契約
/// - 拒む: 面が 16 ビットの幅か高さに収まらないか、中身がゲストのメモリにあれば内部の不変条件の違反
/// - 後: 読むと、面の全ての画素が塗られている @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 資源を借りた後で、中身がゲストのメモリに在ると分かって止まる。中身は変えない
///
/// 篩型で絞らない: 位置はどの値でも (資源の外は塗らない)
#[flux_rs::spec(fn(&mut Dxgi, Id, &[(u32, u32, u32, u32)], Vec<u8>, Vec<u8>) -> Result<(), End>)]
fn fill(dxgi: &mut Dxgi, id: Id, view: &[(u32, u32, u32, u32)], pixel: Vec<u8>, mask: Vec<u8>) -> Result<(), End> {
    let odd = || state("塗りつぶす面");
    let mut surfaces = Vec::new();
    let mut painted = 0usize;
    for (start, pitch, height, width) in view {
        let surface = Slab {
            offset: usize::try_from(*start).map_err(|_| odd())?,
            row: usize::try_from(*pitch).map_err(|_| odd())?,
            width: u16::try_from(*width).map_err(|_| odd())?,
            height: u16::try_from(*height).map_err(|_| odd())?,
        };
        painted = painted.saturating_add(surface.row.saturating_mul(usize::from(surface.height)));
        surfaces.push(surface);
    }
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(odd()) };
    let covers = painted == old.len() && mask.iter().all(|bits| *bits == 0xFF);
    let painted = Contents::painted(vec![core::mem::take(old)], &[covers], Action::Fill(0, Rc::new(Fill { surfaces, pixel, mask })));
    *old = painted.into_iter().next().unwrap_or_default();
    Ok(())
}

/// ID3D11DeviceContext::ClearRenderTargetView。
///
/// # 契約
/// - 拒む: 文脈と描く先でない、測っていない形、読めない番地なら `End`
/// - 後: 見える全ての画素が色の値 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn clear_render_target_view(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view, rgba): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearRenderTargetView";
    ctx.dll().context(API, this)?;
    let (_, found) = ctx.dll().view(API, view, Role::Target)?;
    let (resource, format, planes) = (found.resource, found.format, planes(ctx.dll(), found)?);
    let rgba = super::create::words(ctx, API, rgba)?.ok_or(unsupported(API, D3d11Case::BadPointer))?;
    let pixel = color(format, rgba).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    let mask = vec![0xFF; pixel.len()];
    fill(ctx.dll_mut(), resource, &planes, pixel, mask)?;
    Ok(Reply::Return(0))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn clear_depth_stencil_view(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view, flags, value, stencil): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ClearDepthStencilView";
    ctx.dll().context(API, this)?;
    let (_, found) = ctx.dll().view(API, view, Role::Depth)?;
    if found.read_only() {
        return Err(unsupported(API, D3d11Case::ReadOnlyDepth));
    }
    let (resource, format, planes) = (found.resource, found.format, planes(ctx.dll(), found)?);
    if !depth_range(value) || flags & (DEPTH | STENCIL) == 0 {
        return Ok(Reply::Return(0));
    }
    let (pixel, mask) = depth(format, flags, value, stencil).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    fill(ctx.dll_mut(), resource, &planes, pixel, mask)?;
    Ok(Reply::Return(0))
}
