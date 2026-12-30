//! 見え方の塗りつぶし (ClearRenderTargetView・ClearUnorderedAccessView・ClearDepthStencilView と、四角の中だけの ClearView)。

use sake_raster::texel::encode::{Cleared, color, depth, depth_range, raw};
use sake_raster::texel::integral;
use sake_winapi::args::{ComObject, Flags, Number, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation};

use super::super::queries::{Told, tell, told};
use super::super::{Binding, Dropped, Rebinding};
use super::{any_view, held, live, view_as};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::clear::{DEPTH, STENCIL, Sheet, planes, shade};
use crate::lives::Id;
use crate::object::commands::Command;
use crate::object::lookup::missing;
use crate::object::parts::View;
use crate::view::Role;

/// 塗りつぶす見え方。
struct Canvas {
    /// 命令を出す文脈。
    context: Id,
    /// 見る資源。
    resource: Id,
    /// 形。
    format: u32,
    /// 語の並びとして見えるか。
    words: bool,
    /// 見える面。
    planes: Vec<Sheet>,
}

/// 文脈 `context` が見え方 `view` を塗るときの画布。
fn canvas(binding: &Binding<'_>, context: Id, view: &View) -> Result<Canvas, Halt> {
    let planes = planes(held(binding.objects, view.resource)?, view).ok_or_else(|| missing("見え方の見る番が無い"))?;
    Ok(Canvas { context, resource: view.resource, format: view.format, words: view.words(), planes })
}

/// ゲストの番地 `at` の四つの語。
fn four(guest: &mut Guest<'_>, at: Va) -> Result<[u32; 4], Halt> {
    if at.get() == 0 {
        return Err(Halt::Refused(D3d11CoreCase::BadPointer.into()));
    }
    guest.words(at)
}

/// 画布の面 `sheets` を画素 `pixel` の覆うビット `mask` で塗る命令を出す。
fn fill(canvas: &Canvas, sheets: Vec<Sheet>, apart: bool, (pixel, mask): (Vec<u8>, Vec<u8>)) -> Told {
    tell(canvas.context, vec![Command::Fill { resource: canvas.resource, sheets, apart, pixel, mask }])
}

/// 画布の全ての画素を `pixel` にする。画素が無ければ測っていない形。
fn paint(canvas: Canvas, pixel: Option<Vec<u8>>) -> Told {
    let pixel = pixel.ok_or_else(|| Halt::Refused(D3d11CoreCase::ClearFormat.into()))?;
    let mask = vec![0xFF; pixel.len()];
    let sheets = canvas.planes.clone();
    fill(&canvas, sheets, true, (pixel, mask))
}

/// 四つの語で全体を塗る方法の、画布と語。命令を捨てる文脈なら `None`。
fn wholly(binding: &mut Binding<'_>, role: Role, (this, view, values): (ComObject, ComObject, Va)) -> Result<Option<(Canvas, [u32; 4])>, Halt> {
    let Some(context) = live(binding.objects, this.0)? else { return Ok(None) };
    let (_, found) = view_as(binding.objects, view.0, role)?;
    let canvas = canvas(binding, context, found)?;
    Ok(Some((canvas, four(&mut binding.guest, values)?)))
}

/// ゲストの D3D11_RECT の `count` 個の並び (左・上・右・下の組)。
fn rectangles(guest: &mut Guest<'_>, list: Va, count: u32) -> Result<Vec<[i32; 4]>, Halt> {
    let bad = || Halt::Refused(D3d11CoreCase::BadPointer.into());
    let mut found = Vec::new();
    for at in 0..count {
        let place = Table { base: list.get(), stride: 16 }.at(at).filter(|_| list.get() != 0).ok_or_else(bad)?;
        let rect: [u32; 4] = guest.words(Va::new(place))?;
        found.push(rect.map(u32::cast_signed));
    }
    Ok(found)
}

/// ID3D11DeviceContext::ClearDepthStencilView の引数。
type DepthArgs = (ComObject, ComObject, Flags, SingleBits, Number);

/// 深さとステンシルを塗る。
fn deepen(binding: &Binding<'_>, (this, view, flags, value, stencil): DepthArgs) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let (_, found) = view_as(binding.objects, view.0, Role::Depth)?;
    if found.read_only() {
        return Err(Halt::Refused(D3d11CoreCase::ReadOnlyDepth.into()));
    }
    let canvas = canvas(binding, context, found)?;
    if !depth_range(value.0) || flags.0 & (DEPTH | STENCIL) == 0 {
        return told();
    }
    let fresh = depth(canvas.format, Cleared { flags: flags.0, depth: value.0, stencil: stencil.0 }).ok_or_else(|| Halt::Refused(D3d11CoreCase::ClearFormat.into()))?;
    let sheets = canvas.planes.clone();
    fill(&canvas, sheets, true, fresh)
}

/// 見え方の四角の中だけを塗る。
fn within(mut binding: Binding<'_>, (this, view, values, rects, count): (ComObject, ComObject, Va, Va, Number)) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let (_, found) = any_view(binding.objects, view.0)?;
    let role = found.role;
    if role == Role::Shader {
        return told();
    }
    let canvas = canvas(&binding, context, found)?;
    let values = four(&mut binding.guest, values)?;
    let fresh = shade(role, canvas.format, canvas.words, values).ok_or_else(|| Halt::Refused(D3d11CoreCase::ClearFormat.into()))?;
    let rects = rectangles(&mut binding.guest, rects, count.0)?;
    if rects.is_empty() {
        let sheets = canvas.planes.clone();
        return fill(&canvas, sheets, true, fresh);
    }
    let bytes = u32::try_from(fresh.0.len()).map_err(|_| missing("画素のバイト数"))?;
    let mut cut = Vec::new();
    for sheet in &canvas.planes {
        for rect in &rects {
            cut.extend(sheet.cut(bytes, *rect));
        }
    }
    if cut.is_empty() { told() } else { fill(&canvas, cut, false, fresh) }
}

issuing! {
    /// ID3D11DeviceContext::ClearRenderTargetView。
    ///
    /// # 契約
    /// - 拒む: 文脈と描く先でない、測っていない形、0 か読めない番地
    /// - 後: 見える全ての画素を色の値にする命令を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_clear_paints_every_seen_pixel) @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ClearRenderTargetView((ComObject, ComObject, Va)) = |mut binding: Binding<'_>, args| {
        let Some((canvas, rgba)) = wholly(&mut binding, Role::Target, args)? else { return told() };
        let format = canvas.format;
        paint(canvas, color(format, rgba))
    };
    /// ID3D11DeviceContext::ClearUnorderedAccessViewUint。
    ///
    /// # 契約
    /// - 拒む: 文脈と順番の無い見え方でない、測っていない形、0 か読めない番地
    /// - 後: 画素の欄が値の下の桁。構造の並びと生の見え方は全ての語が最初の値 @test(sake_d3d11_core::object::binding::tests::issuing::a_clear_paints_every_seen_pixel) @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ClearUnorderedAccessViewUint((ComObject, ComObject, Va)) = |mut binding: Binding<'_>, args| {
        let Some((canvas, values)) = wholly(&mut binding, Role::Unordered, args)? else { return told() };
        let [first, ..] = values;
        let pixel = if canvas.words { Some(first.to_le_bytes().to_vec()) } else { raw(canvas.format, values) };
        paint(canvas, pixel)
    };
    /// ID3D11DeviceContext::ClearUnorderedAccessViewFloat。
    ///
    /// # 契約
    /// - 拒む: 文脈と順番の無い見え方でない、測っていない形、0 か読めない番地
    /// - 後: 見える全ての画素が色の値。整数の形・構造の並び・生の見え方は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_clear_paints_every_seen_pixel) @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ClearUnorderedAccessViewFloat((ComObject, ComObject, Va)) = |mut binding: Binding<'_>, args| {
        let Some((canvas, rgba)) = wholly(&mut binding, Role::Unordered, args)? else { return told() };
        if canvas.words || integral(canvas.format) {
            return told();
        }
        let format = canvas.format;
        paint(canvas, color(format, rgba))
    };
    /// ID3D11DeviceContext::ClearDepthStencilView。
    ///
    /// # 契約
    /// - 拒む: 文脈と深さの見え方でない、書くのを止めた見え方
    /// - 後: 旗の選んだ深さとステンシルだけが渡した値。0 から 1 の外の深さは、旗がステンシルだけでも何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_clear_paints_every_seen_pixel) @test(sake::guests d3d11swap::the_default_host_matches_windows)
    ClearDepthStencilView(DepthArgs) = |binding: Binding<'_>, args| deepen(&binding, args);
    /// ID3D11DeviceContext1::ClearView。
    ///
    /// # 契約
    /// - 拒む: 文脈と見え方でない、測っていない形、0 か読めない番地
    /// - 後: 面ごとに、四角の中の画素が色の値。四角の数が 0 なら面の全体。深さは書くのを止めた見え方でも書く。シェーダの見え方は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_clear_paints_every_seen_pixel) @test(sake::guests d3d11rects::the_default_host_matches_windows)
    ClearView((ComObject, ComObject, Va, Va, Number)) = within;
}
