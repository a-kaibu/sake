//! DC のパス (gdi32 の `BeginPath`・`EndPath`・`AbortPath`・`CloseFigure`・`GetPath`・`FlattenPath`・`WidenPath`・
//! `SetMiterLimit`・`GetMiterLimit`, guest/gdipath.golden と guest/widenpath.golden)。塗りと輪郭の関数は [`super::draw`] にある。
//!
//! 記録は [`super::draw`] の線と図形の関数と MoveToEx が足す。パスの持ち方は [`sake_raster::gdi::path`]。

use sake_raster::geom::Point;
use sake_save::Save;
use sake_num::Clamped;
use sake_raster::gdi::path::Bracket;
use sake_raster::gdi::wide::{Cap, Join, Nib};

use super::api::dc_ref_of;
use super::draw::{Stroke, fill_path, geometric_nib, path_to_region, select_clip_path, stroke_and_fill_path, stroke_path, uncut_case};
use super::pen::{PS_GEOMETRIC, PS_NULL};
use super::{Gdi, Hgdi};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{DataLength, Hdc};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

/// パスの関数。
pub static APIS: [Api; 14] = [
    api!(Gdi32, "BeginPath", begin_path),
    api!(Gdi32, "EndPath", end_path),
    api!(Gdi32, "AbortPath", abort_path),
    api!(Gdi32, "CloseFigure", close_figure),
    api!(Gdi32, "GetPath", get_path),
    api!(Gdi32, "FlattenPath", flatten_path),
    api!(Gdi32, "WidenPath", widen_path),
    api!(Gdi32, "SetMiterLimit", set_miter_limit),
    api!(Gdi32, "GetMiterLimit", get_miter_limit),
    api!(Gdi32, "StrokePath", stroke_path),
    api!(Gdi32, "FillPath", fill_path),
    api!(Gdi32, "StrokeAndFillPath", stroke_and_fill_path),
    api!(Gdi32, "PathToRegion", path_to_region),
    api!(Gdi32, "SelectClipPath", select_clip_path),
];

/// 留め継ぎの長さの限り。1 より小さくない単精度の値で、値の並び (ビット) のまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |limit: &MiterLimit| MiterLimit::of(limit.value()).is_some())]
pub struct MiterLimit(u32);

impl MiterLimit {
    /// 作ったときの限り、10。
    pub const INITIAL: MiterLimit = MiterLimit(10.0_f32.to_bits());

    /// `limit` の限り。1 より小さければ `None` (数でない値は受け取る)。
    ///
    /// # 契約
    /// - 後: あれば `limit` は 1 より小さくない @test(sake::guests gdipath::the_default_host_matches_windows)
    fn of(limit: f32) -> Option<MiterLimit> {
        if limit < 1.0 { None } else { Some(MiterLimit(limit.to_bits())) }
    }
}

impl MiterLimit {
    /// 限りの値。
    pub(super) const fn value(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// `GetPath` の失敗の答え、-1。
const NO_PATH: u32 = 0xFFFF_FFFF;

/// DC `dc` のパスを `change` で替えた答え。真なら TRUE、偽なら最後のエラーを変えずに FALSE。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: NULL の DC なら ERROR_INVALID_HANDLE で FALSE @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, &str, Hdc, F) -> Result<Reply, End>)]
fn alter<F: FnOnce(&mut Bracket) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, change: F) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(unsupported(api, Gdi32Case::NotDc))?;
    Ok(Reply::Return(if change(&mut current.path) { TRUE } else { FALSE }))
}

/// GDI の BeginPath: 前のパスか記録を捨て、記録を始める。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn begin_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    alter(ctx, "BeginPath", dc, |path| {
        path.begin();
        true
    })
}

/// GDI の EndPath: 記録を終えて DC のパスにする。記録の途中でなければ FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn end_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    alter(ctx, "EndPath", dc, Bracket::end)
}

/// GDI の AbortPath: パスか記録を捨てる。無くても TRUE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn abort_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    alter(ctx, "AbortPath", dc, |path| {
        *path = Bracket::None;
        true
    })
}

/// GDI の CloseFigure: 記録の途中の開いた図形を閉じる。開いた図形が無くても TRUE、記録の途中でなければ FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn close_figure(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    alter(ctx, "CloseFigure", dc, |path| path.recording().map(sake_raster::gdi::path::Recording::close).is_some())
}

/// GDI の FlattenPath: できたパスの曲線を折れ線にする。できたパスが無ければ FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn flatten_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    alter(ctx, "FlattenPath", dc, |path| path.finished_mut().map(sake_raster::gdi::path::Path::flatten).is_some())
}

/// GDI の WidenPath: できたパスを、選んだペンでなぞった跡の輪郭にする。
///
/// # 契約
/// - 拒む: DC でないハンドルか、測っていないペンか、写像で伸びる太いペンなら `End`
/// - 後: 太さの無い化粧のペンと PS_NULL は 1 画素の実線の丸いペンとしてなぞる。ExtCreatePen の化粧のペンか、できたパスが無ければ、最後のエラーもパスも変えずに FALSE @test(sake::guests widenpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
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
            if current.place.map().shift().is_none() {
                return Err(unsupported(API, Gdi32Case::MappedDrawing));
            }
            geometric_nib(API, current, Stroke { style: pen.style, width: pen.width, user: pen.user })?
        }
        Some(pen) if pen.ext => return Ok(Reply::Return(FALSE)),
        _ => Nib::new(1, Cap::Round, Join::Round),
    };
    if let Some(why) = current.path.finished().and_then(|path| path.figures().iter().find_map(|figure| nib.trace(figure).err())) {
        return Err(unsupported(API, uncut_case(why)));
    }
    alter(ctx, API, dc, |path| path.finished_mut().is_some_and(|path| path.widen(&nib).is_ok()))
}

/// GDI の GetPath: できたパスの点 (論理の座標) と型を書き、点の数を返す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルか、写像を戻せない DC なら `End`
/// - 後: `count` が 0 なら点の数だけを返す。できたパスが無い、`count` が点の数より小さい、書けない出力先なら -1 @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, types, count): (Hdc, Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetPath";
    if dc.0 == 0 {
        return Ok(Reply::Return(NO_PATH));
    }
    let current = dc_ref_of(ctx.dll(), API, dc.0)?;
    let Some(path) = current.path.finished() else { return Ok(Reply::Return(NO_PATH)) };
    let found = path.points();
    let have = u32::clamped(found.len());
    if count.0 == 0 {
        return Ok(Reply::Return(have));
    }
    if count.0.cast_signed() < 0 || host_len(count.0) < found.len() {
        return Ok(Reply::Return(NO_PATH));
    }
    let map = current.place.map();
    let mut spots = Vec::new();
    for &(at, _) in &found {
        let Point { x, y } = map.fixed_to_logical(at).ok_or(unsupported(API, Gdi32Case::MappedDrawing))?;
        spots.extend([x, y].into_iter().flat_map(i32::to_le_bytes));
    }
    let kinds: Vec<u8> = found.iter().map(|&(_, kind)| kind).collect();
    // 書けない出力先が一つでもあれば、どちらも書かない。
    let Some(before) = abi::read_vec(ctx.core().process, ctx.env(), points, spots.len()).or_none()? else { return Ok(Reply::Return(NO_PATH)) };
    if ctx.write_or_raise(points, &spots)?.is_err() {
        return Ok(Reply::Return(NO_PATH));
    }
    if ctx.write_or_raise(types, &kinds)?.is_err() {
        return Ok(Reply::after(ctx.write_or_raise(points, &before)?, Reply::Return(NO_PATH)));
    }
    Ok(Reply::Return(have))
}

/// GDI の SetMiterLimit: 留め継ぎの限りを替え、`old` が NULL でなければ前の限りを書く。1 より小さければ何も変えずに FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, f32, Va)) -> Result<Reply, End>)]
fn set_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, limit, old): (Hdc, f32, Va)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let Some(limit) = MiterLimit::of(limit) else { return Ok(Reply::Return(FALSE)) };
    let MiterLimit(before) = dc_ref_of(ctx.dll(), "SetMiterLimit", dc.0)?.attributes.miter;
    ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(state("DC が無い"))?.attributes.miter = limit;
    if old.get() != 0 && ctx.write_or_raise(old, &before.to_le_bytes())?.is_err() {
        return Ok(Reply::Return(FALSE));
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の GetMiterLimit: 留め継ぎの限りを書く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let MiterLimit(limit) = dc_ref_of(ctx.dll(), "GetMiterLimit", dc.0)?.attributes.miter;
    if ctx.write_or_raise(out, &limit.to_le_bytes())?.is_err() {
        return Ok(Reply::Return(FALSE));
    }
    Ok(Reply::Return(TRUE))
}
