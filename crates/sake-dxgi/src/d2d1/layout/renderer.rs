//! 文字の並びを描くあいだに DirectWrite が呼び返す、描く側のインターフェイス。

use sake_d2d1_core::places::{Placed, per_dip};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};
use sake_vector::cover::hinted;
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::Canvas;
use sake_vector::real::Real;
use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::draw::{inked, paint};
use crate::d2d1::factory::reals;
use crate::d2d1::object::{given, stranger, wanted_iid};
use crate::d2d1::target::target;
use crate::d2d1::text::glyph_run;
use super::{Painter, painter, unmeasured};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// IUnknown・IDWritePixelSnapping・IDWriteTextRenderer の IID。
const ANSWERED: [[u8; 16]; 3] = [
    guid(0x00000000_0000_0000_C000_000000000046),
    guid(0xEAF3A2DA_ECF4_4D24_B644_B34F6842024B),
    guid(0xEF8A8135_5CC6_45FE_8825_C5A0724EB819),
];

/// IDWriteTextRenderer::QueryInterface。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、NULL の IID か出力先なら `End`
/// - 後: IUnknown・IDWritePixelSnapping・IDWriteTextRenderer には自分と S_OK、他は NULL と E_NOINTERFACE @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn query_renderer(ctx: &mut Ctx<'_, '_, D2d1>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::QueryInterface";
    painter(ctx, API, this.0)?;
    let iid = match wanted_iid(ctx, API, iid, out)? {
        Ok(iid) => iid,
        Err(raised) => return Ok(raised),
    };
    let (answer, code) = if ANSWERED.contains(&iid) { (this.0, S_OK) } else { (0, E_NOINTERFACE) };
    if answer != 0 {
        ctx.dll_mut().objects.add_ref(answer, stranger(API))?;
    }
    Ok(Reply::after(ctx.write_or_raise(out, &answer.to_le_bytes())?, Reply::Return(code)))
}

/// `value` の語を `out` へ書いて S_OK。
fn told(ctx: &mut Ctx<'_, '_, D2d1>, out: Va, value: &[u32]) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(value))?, Reply::Return(S_OK)))
}

/// IDWritePixelSnapping::IsPixelSnappingDisabled。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: D2D1_DRAW_TEXT_OPTIONS_NO_SNAP なら TRUE @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn snapping_disabled(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::IsPixelSnappingDisabled";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    told(ctx, out, &[u32::from(painter.unsnapped)])
}

/// IDWritePixelSnapping::GetCurrentTransform。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: 描画先の変換の行列 @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn current_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::GetCurrentTransform";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    let matrix = target(ctx.dll(), API, painter.target)?.state.matrix;
    told(ctx, out, &matrix)
}

/// 一インチの点の数 `dots` の、1 DIP の画素の数 (横)。
pub(super) fn dips(dots: [Real; 2]) -> Real {
    let [across, _] = per_dip(dots);
    across
}

/// IDWritePixelSnapping::GetPixelsPerDip。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: 描画先の横の DPI ÷ 96 @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn pixels_per_dip(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::GetPixelsPerDip";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    let dots = target(ctx.dll(), API, painter.target)?.dots;
    told(ctx, out, &[dips(dots).bits()])
}

/// IDWriteTextRenderer::DrawGlyphRun。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果があるか、DrawGlyphRun の拒む並びなら `End`
/// - 後: 描き手のブラシで ID2D1RenderTarget::DrawGlyphRun と同じに描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn renderer_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, measuring, run, _description, effect): (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawGlyphRun";
    let painter = painter(ctx, API, this.0)?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    glyph_run(ctx, painter.target, [x, y], run, painter.brush, measuring.0)
}

/// 下線と取り消し線の長方形を塗る。`words` は幅・太さ・基線からのずれ・読む向き・測り方。GDI の測り方の線は、画素の境に置き、描画先の設定によらず縁をぼかさない。
///
/// # 契約
/// - 拒む: 右から左の線と、[`inked`] の断るブラシなら `End`
/// - 後: 原点の右へ幅、ずれの下へ太さの長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows) @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Painter, [Real; 2], [u32; 5]) -> Result<Reply, End>)]
fn ruled(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, painter: Painter, [x, y]: [Real; 2], [width, thickness, offset, direction, measuring]: [u32; 5]) -> Result<Reply, End> {
    if direction != 0 {
        return Err(unmeasured(api));
    }
    let [width, thickness, offset] = reals([width, thickness, offset]);
    let rect = Placed { origin: [x, y], size: [width, thickness] }.lowered(offset).edges();
    paint(ctx, api, painter.target, |dll, canvas: Canvas| {
        // GDI の測り方の線は、画素の境に置いて縁をぼかさない。
        let smooth = canvas.smooth && measuring == 0;
        let snapped = if measuring == 0 { None } else { hinted(canvas.matrix, rect) };
        let (canvas, rect) = match snapped {
            Some(snapped) => (Canvas { matrix: IDENTITY, smooth, ..canvas }, snapped),
            None => (Canvas { smooth, ..canvas }, rect),
        };
        inked(dll, api, painter.brush, (&canvas, canvas.place(rect).map_err(D2d1Case::from)))
    })?;
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextRenderer::DrawUnderline。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果、右から左の線なら `End`
/// - 後: 下線の長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn draw_underline(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawUnderline";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[line])?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    match ctx.read_or_raise::<[u32; 8]>(line)? {
        Ok([width, thickness, offset, _height, direction, _flow, _locale, measuring]) => ruled(ctx, API, painter, [x, y], [width, thickness, offset, direction, measuring]),
        Err(raised) => Ok(raised),
    }
}

/// IDWriteTextRenderer::DrawStrikethrough。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果、右から左の線なら `End`
/// - 後: 取り消し線の長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn draw_strikethrough(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawStrikethrough";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[line])?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    match ctx.read_or_raise::<[u32; 7]>(line)? {
        Ok([width, thickness, offset, direction, _flow, _locale, measuring]) => ruled(ctx, API, painter, [x, y], [width, thickness, offset, direction, measuring]),
        Err(raised) => Ok(raised),
    }
}
