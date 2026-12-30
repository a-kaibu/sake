//! バッファの画素を直に変える関数。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::args::{Alpha, PaintBuffer};
use sake::win::ctx::Ctx;
use sake::win::geom::Point;
use sake::win::state;
use sake_uxtheme_core::buffered::{self as rules, Change};

use super::{E_FAIL, E_INVALIDARG, S_OK, called, cleared, paint, rect_at};
use crate::uxtheme::Uxtheme;
use crate::uxtheme::cases::UxthemeCase;

/// この組の関数の表。
pub(in crate::uxtheme) static APIS: [Api; 2] = [
    api!(Uxtheme, "BufferedPaintClear", buffered_paint_clear),
    api!(Uxtheme, "BufferedPaintSetAlpha", buffered_paint_set_alpha),
];

/// `BufferedPaintClear(paint, rect)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: ハンドルが NULL なら E_FAIL。左右か上下の逆の `rect` は E_INVALIDARG。他は `rect` (NULL なら全体) と重なる画素を 0 にして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer, Va)) -> Result<Reply, End>)]
fn buffered_paint_clear(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect): (PaintBuffer, Va)) -> Result<Reply, End> {
    repaint(ctx, "BufferedPaintClear", handle.0, rect.get(), Change::Erase)
}

/// `BufferedPaintSetAlpha(paint, rect, alpha)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: ハンドルが NULL なら E_FAIL。左右か上下の逆の `rect` は E_INVALIDARG。装置のビットマップと白黒のバッファは E_FAIL。他は `rect` (NULL なら全体) と重なる画素の上の 8 ビットだけを `alpha` にして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer, Va, Alpha)) -> Result<Reply, End>)]
fn buffered_paint_set_alpha(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect, alpha): (PaintBuffer, Va, Alpha)) -> Result<Reply, End> {
    let [alpha, _, _, _] = alpha.0.to_le_bytes();
    repaint(ctx, "BufferedPaintSetAlpha", handle.0, rect.get(), Change::Alpha(alpha))
}

/// 画素の一部を変える ([`buffered_paint_clear`] と [`buffered_paint_set_alpha`])。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: 二つの関数の答え @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, u32, Change) -> Result<Reply, End>)]
fn repaint(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, handle: u32, rect: u32, change: Change) -> Result<Reply, End> {
    called(ctx);
    let area = rect_at(ctx, api, rect)?;
    let Some(paint) = paint(ctx, api, handle)? else {
        return cleared(ctx, E_FAIL);
    };
    if area.is_some_and(rules::turned) {
        return cleared(ctx, E_INVALIDARG);
    }
    if !change.fits(paint.form) {
        return cleared(ctx, E_FAIL);
    }
    let Some(part) = paint.part(area) else {
        return cleared(ctx, S_OK);
    };
    let (start, layout) = (paint.buffer.bits(), paint.buffer.layout());
    let process = ctx.process();
    for y in part.top..part.bottom {
        const OUTSIDE: &str = "描画のバッファの画素の帯";
        let band = layout.span(y, part.left..part.right).ok_or(state(OUTSIDE))?;
        let at = Va::new(band.address(start.get()).ok_or(state(OUTSIDE))?);
        let len = usize::try_from(band.len).map_err(|_| state(OUTSIDE))?;
        let mut bytes = abi::read_vec(process, ctx.env(), at, len).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)?;
        for x in part.left..part.right {
            let raw = band.get(&bytes, Point { x, y }).ok_or(state(OUTSIDE))?;
            band.put(&mut bytes, Point { x, y }, change.raw(raw)).ok_or(state(OUTSIDE))?;
        }
        abi::write_bytes(process, ctx.env(), at, &bytes).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)?;
    }
    cleared(ctx, S_OK)
}
