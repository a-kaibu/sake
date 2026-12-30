//! 文字の並びを描くあいだに DirectWrite が呼び返す、描く側のインターフェイス。

use sake_d2d1_core::places::per_dip;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};
use sake_vector::real::Real;
use crate::d2d1::D2d1;
use crate::d2d1::object::{stranger, wanted_iid};
use crate::d2d1::text::glyph_run;
use super::{painter, unmeasured};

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

/// 一インチの点の数 `dots` の、1 DIP の画素の数 (横)。
pub(super) fn dips(dots: [Real; 2]) -> Real {
    let [across, _] = per_dip(dots);
    across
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
