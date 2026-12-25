//! 描く先と深さを塗りつぶす方法 (ClearRenderTargetView・ClearUnorderedAccessView・ClearDepthStencilView と、四角の中だけの ClearView)。

use std::rc::Rc;

use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Number, SingleBits};
use sake_raster::texel::encode::{color, depth, depth_range, raw, stencil, uint};
use super::store::Memory;
use sake_raster::texel::integral;
use sake_d3d11_core::unit::unit;
use super::view::View;
use sake_d3d11_core::view::{Dimension, Role};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Id;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::paint::{Action, Fill, Slab};
use sake::guest::len64;
use sake::win::state;

/// 塗る面を選ぶ旗: 深さとステンシル (D3D11_CLEAR_DEPTH・D3D11_CLEAR_STENCIL)。
const DEPTH: u32 = 1;
/// [`DEPTH`] の次の旗。
const STENCIL: u32 = 2;
/// 面の一行の画素の上限 ([`Slab::width`] に収まる数)。
const WIDEST: u32 = 0xFFFF;

/// 見え方の見る一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Sheet {
    /// 中身の中の、最初の行の先頭。
    pub(super) start: u32,
    /// 行の歩幅。
    pub(super) pitch: u32,
    /// 行の数。
    pub(super) height: u32,
    /// 一行の画素の数。
    pub(super) width: u32,
}

impl Sheet {
    /// 一画素が `pixel` バイトの面の、四角 `rect` (左・上・右・下) の中。
    ///
    /// # 契約
    /// - 拒む: 面と重ならないか、空か逆さの四角は `None`
    /// - 後: 面の端で切った四角の画素だけの面 @test(sake::guests d3d11rects::the_default_host_matches_windows) @kani(d3d11_cut_sheets)
    ///
    /// 篩型で絞らない: 四角はどの値でも (面の端で切る)
    pub(super) fn cut(self, pixel: u32, rect: [i32; 4]) -> Option<Self> {
        let [left, top, right, bottom] = rect;
        let clip = |low: i32, high: i32, edge: u32| {
            let low = low.max(0).cast_unsigned();
            let long = high.max(0).cast_unsigned().min(edge).checked_sub(low)?;
            (long != 0).then_some((low, long))
        };
        let ((x, width), (y, height)) = clip(left, right, self.width).zip(clip(top, bottom, self.height))?;
        let start = y.checked_mul(self.pitch)?.checked_add(x.checked_mul(pixel)?)?.checked_add(self.start)?;
        Some(Self { start, height, width, ..self })
    }

    /// 一画素が `pixel` バイトの面を、[`WIDEST`] 画素までの幅の面に分ける。
    ///
    /// # 契約
    /// - 拒む: 16 ビットに収まらない高さか、位置があふれれば `None`
    /// - 後: 左から並べると元の面になる @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 面はどの値でも (あふれは拒む)
    fn slabs(self, pixel: u32) -> Option<Vec<Slab>> {
        let (row, height) = (usize::try_from(self.pitch).ok()?, u16::try_from(self.height).ok()?);
        let mut made = Vec::new();
        let mut at = 0u32;
        while at < self.width {
            let wide = self.width.saturating_sub(at).min(WIDEST);
            let offset = usize::try_from(at.checked_mul(pixel)?.checked_add(self.start)?).ok()?;
            made.push(Slab { offset, row, width: u16::try_from(wide).ok()?, height });
            at = at.checked_add(wide)?;
        }
        Some(made)
    }
}

/// 見え方 `view` の見る面。
///
/// # 契約
/// - 拒む: 資源か番が無ければ内部の不変条件の違反
/// - 後: 段の面を、3D のテクスチャは奥行き、他は枚の順に並べる。バッファは見える要素を一行に並べ、語の並びとして見えるものは 4 バイトを一画素と数える @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn planes(dxgi: &Dxgi, view: &View) -> Result<Vec<Sheet>, End> {
    let gone = || state("見え方の見る番が無い");
    let resource = dxgi.resource_of(view.resource)?;
    let ((mip, _), (first, count)) = (view.range.mips, view.range.slices);
    if view.dimension == Dimension::Elements {
        let bytes = if view.format == 0 { *resource.desc.last().ok_or_else(gone)? } else { unit(view.format).ok_or_else(gone)?.bytes };
        let (start, length) = first.checked_mul(bytes).zip(count.checked_mul(bytes)).ok_or_else(gone)?;
        let pixel = if view.words() { 4 } else { bytes };
        return Ok(vec![Sheet { start, pitch: length, height: 1, width: length.checked_div(pixel).ok_or_else(gone)? }]);
    }
    let mut found = Vec::new();
    for at in first..first.saturating_add(count) {
        let (slice, z) = if view.dimension == Dimension::Volume { (0, at) } else { (at, 0) };
        let part = resource.at(mip, slice).ok_or_else(gone)?;
        let start = part.level.slice.checked_mul(z).and_then(|z| part.offset.checked_add(z)).ok_or_else(gone)?;
        let [width, height, _] = part.level.size;
        found.push(Sheet { start, pitch: part.level.row, height, width });
    }
    Ok(found)
}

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
    let mut surfaces = Vec::new();
    let mut painted = 0u64;
    for sheet in sheets {
        painted = painted.saturating_add(u64::from(sheet.pitch).saturating_mul(u64::from(sheet.height)));
        surfaces.extend(sheet.slabs(bytes).ok_or_else(odd)?);
    }
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(odd()) };
    let covers = apart && painted == len64(old.size()) && mask.iter().all(|bits| *bits == 0xFF);
    let painted = Contents::painted(vec![core::mem::take(old)], &[covers], Action::Fill(0, Rc::new(Fill { surfaces, pixel, mask })));
    *old = painted.into_iter().next().ok_or_else(odd)?;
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
    planes: Vec<Sheet>,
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
    let fresh = depth(format, flags.0, value.0, stencil.0).ok_or(unsupported(API, D3d11Case::ClearFormat))?;
    fill(ctx.dll_mut(), resource, &planes, true, fresh)?;
    Ok(Reply::Return(0))
}

/// 種類 `role`・形 `format` の見え方を、ClearView が四つの値 `values` で塗る一画素と、書くビットの覆い。
///
/// # 契約
/// - 拒む: 測っていない形は `None`
/// - 後: 深さは最初の値 (整数の形では 0 から 1 に止める)、ステンシルは二つ目の値。語の並びとして見えるものは、最初の値の小数を捨てた符号の無い整数。他は色の値 @test(sake::guests d3d11rects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (全ての語で定まる)
fn shade(role: Role, format: u32, words: bool, values: [u32; 4]) -> Option<(Vec<u8>, Vec<u8>)> {
    let [first, second, ..] = values;
    if role == Role::Depth {
        return depth(format, DEPTH | STENCIL, first, stencil(second));
    }
    let pixel = if words { uint(first, 32).to_le_bytes().to_vec() } else { color(format, values)? };
    let mask = vec![0xFF; pixel.len()];
    Some((pixel, mask))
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
    ctx.dll().context(API, this.0)?;
    let found = ctx.dll().any_view(API, view.0)?;
    let (role, resource, format, words) = (found.role, found.resource, found.format, found.words());
    if role == Role::Shader {
        return Ok(Reply::Return(0));
    }
    let whole = planes(ctx.dll(), found)?;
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
