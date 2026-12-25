//! DC のパス (gdi32 の `BeginPath`・`EndPath`・`AbortPath`・`CloseFigure`・`GetPath`・`FlattenPath`・`SetMiterLimit`・
//! `GetMiterLimit`, guest/gdipath.golden)。
//!
//! 記録は [`super::draw`] の線と図形の関数と MoveToEx が足す。パスの持ち方は [`sake_raster::gdi::path`]。

use sake_num::Clamped;
use sake_raster::gdi::path::Bracket;

use super::api::dc_ref_of;
use super::{Gdi, Hgdi};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{DataLength, Hdc};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

/// パスの関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "BeginPath", begin_path),
    api!(Gdi32, "EndPath", end_path),
    api!(Gdi32, "AbortPath", abort_path),
    api!(Gdi32, "CloseFigure", close_figure),
    api!(Gdi32, "GetPath", get_path),
    api!(Gdi32, "FlattenPath", flatten_path),
    api!(Gdi32, "SetMiterLimit", set_miter_limit),
    api!(Gdi32, "GetMiterLimit", get_miter_limit),
];

/// 留め継ぎの長さの限り。1 以上の単精度の数で、値の並び (ビット) のまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MiterLimit(u32);

impl MiterLimit {
    /// 作ったときの限り、10。
    pub const INITIAL: MiterLimit = MiterLimit(10.0_f32.to_bits());

    /// `limit` の限り。1 より小さいか数でなければ `None`。
    ///
    /// # 契約
    /// - 後: あれば `limit` は 1 以上 @test(sake::guests gdipath::the_default_host_matches_windows)
    fn of(limit: f32) -> Option<MiterLimit> {
        (limit >= 1.0).then_some(MiterLimit(limit.to_bits()))
    }
}

/// `GetPath` の失敗の答え、-1。
const NO_PATH: u32 = 0xFFFF_FFFF;

/// DC `dc` のパスを `change` で替えた答え。真なら TRUE、偽なら ERROR_CAN_NOT_COMPLETE で FALSE。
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
    if change(&mut current.path) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::CAN_NOT_COMPLETE, FALSE) }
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

/// GDI の GetPath: できたパスの点 (論理の座標) と型を書き、点の数を返す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、伸縮か世界の変換のある DC なら `End`
/// - 後: `count` が 0 なら点の数だけを返す。できたパスが無い、`count` が点の数より小さい、書けない出力先なら -1 @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, types, count): (Hdc, Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetPath";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, NO_PATH);
    }
    let current = dc_ref_of(ctx.dll(), API, dc.0)?;
    let Some(path) = current.path.finished() else { return ctx.fail(WinError::CAN_NOT_COMPLETE, NO_PATH) };
    let found = path.points();
    let have = u32::clamped(found.len());
    if count.0 == 0 {
        return Ok(Reply::Return(have));
    }
    if host_len(count.0) < found.len() {
        return ctx.fail(WinError::INVALID_PARAMETER, NO_PATH);
    }
    let shift = current.shift(API)?;
    let mut spots = Vec::new();
    for &((x, y), _) in &found {
        let (x, y) = shift.logical(x, y);
        spots.extend([i32::clamped(x), i32::clamped(y)].into_iter().flat_map(i32::to_le_bytes));
    }
    let kinds: Vec<u8> = found.iter().map(|&(_, kind)| kind).collect();
    for (at, bytes) in [(points, spots), (types, kinds)] {
        if ctx.write_or_raise(at, &bytes)?.is_err() {
            return ctx.fail(WinError::INVALID_PARAMETER, NO_PATH);
        }
    }
    Ok(Reply::Return(have))
}

/// GDI の SetMiterLimit: 留め継ぎの限りを替え、`old` が NULL でなければ前の限りを書く。1 より小さければ何も変えずに FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, f32, Va)) -> Result<Reply, End>)]
fn set_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, limit, old): (Hdc, f32, Va)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let Some(limit) = MiterLimit::of(limit) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let MiterLimit(before) = dc_ref_of(ctx.dll(), "SetMiterLimit", dc.0)?.attributes.miter;
    ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(state("DC が無い"))?.attributes.miter = limit;
    if old.get() != 0 && ctx.write_or_raise(old, &before.to_le_bytes())?.is_err() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の GetMiterLimit: 留め継ぎの限りを書く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let MiterLimit(limit) = dc_ref_of(ctx.dll(), "GetMiterLimit", dc.0)?.attributes.miter;
    if ctx.write_or_raise(out, &limit.to_le_bytes())?.is_err() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}
