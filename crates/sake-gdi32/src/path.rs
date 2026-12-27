//! DC のパス (gdi32 の `BeginPath`・`EndPath`・`AbortPath`・`CloseFigure`・`GetPath`・`FlattenPath`・`WidenPath`・
//! `SetMiterLimit`・`GetMiterLimit`, guest/gdipath.golden と guest/widenpath.golden)。塗りと輪郭の関数は [`super::draw`] にある。
//!
//! 記録は [`super::draw`] の線と図形の関数と MoveToEx が足す。記録と読み取りの処理は [`sake_gdi32_core::paths`]。

use sake_raster::gdi::path::Bracket;
use sake_raster::gdi::wide::{Cap, Join, Nib};

use super::api::dc_ref_of;
use super::draw::{fill_path, path_to_region, select_clip_path, stopped, stroke_and_fill_path, stroke_path};
use sake_gdi32_core::ink::Stroke;
use sake_gdi32_core::stroke::{geometric_nib, uncut_case};
use super::pen::{PS_GEOMETRIC, PS_NULL};
use super::{Gdi, Hgdi};
use sake_gdi32_core::paths::Paths;
use sake_gdi32_core::paths::calls::{self, Altering, Reading};
use sake::end::End;
use sake::win::step::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Hdc;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

/// パスの関数。
pub static APIS: [Api; 14] = [
    api!(Gdi32, "BeginPath", pure(table) calls::begin_path),
    api!(Gdi32, "EndPath", pure(table) calls::end_path),
    api!(Gdi32, "AbortPath", pure(table) calls::abort_path),
    api!(Gdi32, "CloseFigure", pure(table) calls::close_figure),
    api!(Gdi32, "GetPath", pure(reading) calls::get_path),
    api!(Gdi32, "FlattenPath", pure(table) calls::flatten_path),
    api!(Gdi32, "WidenPath", widen_path),
    api!(Gdi32, "SetMiterLimit", narrow pure(reading) calls::set_miter_limit),
    api!(Gdi32, "GetMiterLimit", pure(reading) calls::get_miter_limit),
    api!(Gdi32, "StrokePath", stroke_path),
    api!(Gdi32, "FillPath", fill_path),
    api!(Gdi32, "StrokeAndFillPath", stroke_and_fill_path),
    api!(Gdi32, "PathToRegion", path_to_region),
    api!(Gdi32, "SelectClipPath", select_clip_path),
];

/// 状態の関数が借りる DC の表。
fn table<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Altering<'a> {
    let bits = crate::mapping::bits(ctx);
    Altering { dcs: ctx.dll_mut(), bits }
}

/// 状態の関数が借りる DC の表とゲストのメモリ。
fn reading<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Reading<'a> {
    let bits = crate::mapping::bits(ctx);
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Reading { bits, dcs: gdi, guest: Guest::new(env, process) }
}

impl Paths for Gdi {
    fn path(&self, dc: Hdc) -> Option<&Bracket> {
        self.dc_ref(Hgdi(dc.0)).map(|dc| &dc.path)
    }

    fn path_mut(&mut self, dc: Hdc) -> Option<&mut Bracket> {
        self.dc_state_mut(Hgdi(dc.0)).map(|dc| &mut dc.path)
    }
}

/// GDI の WidenPath: できたパスを、選んだペンでなぞった跡の輪郭にする。
///
/// # 契約
/// - 拒む: DC でないハンドルか、測っていないペンか、写像で伸びる太いペンなら `End`
/// - 後: 太さの無い化粧のペンと PS_NULL は 1 画素の実線の丸いペンとしてなぞる。ExtCreatePen の化粧のペンか、できたパスが無ければ、最後のエラーもパスも変えずに FALSE @test(sake::guests widenpath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn widen_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "WidenPath";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let current = dc_ref_of(ctx.dll(), API, dc.0)?;
    if current.path.finished().is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let nib = match ctx.dll().pen_on(current) {
        Some(pen) if pen.style & 0xF != PS_NULL && (pen.width > 1 || pen.style & PS_GEOMETRIC != 0) => {
            if current.place().map().shift().is_none() {
                return Err(unsupported(API, Gdi32Case::MappedDrawing));
            }
            geometric_nib(current, Stroke { style: pen.style, width: pen.width, user: pen.user }).map_err(|halt| stopped(API, halt))?
        }
        Some(pen) if pen.ext => return Ok(Reply::Return(FALSE)),
        _ => Nib::new(1, Cap::Round, Join::Round),
    };
    if let Some(why) = current.path.finished().and_then(|path| path.figures().iter().find_map(|figure| nib.trace(figure).err())) {
        return Err(unsupported(API, uncut_case(why)));
    }
    let widened = ctx.dll_mut().path_mut(dc).ok_or(state("DC が無い"))?.finished_mut().is_some_and(|path| path.widen(&nib).is_ok());
    Ok(Reply::Return(if widened { TRUE } else { FALSE }))
}
