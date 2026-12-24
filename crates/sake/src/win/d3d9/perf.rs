//! 計測の印 (D3DPERF_*) と、デバッグの版の出力の関数 (DebugSetMute)。計測の道具はつながっていないので、印は何も起こさない。
//!
//! Windows 実機 (guest/d3d9perf.golden): D3DPERF_BeginEvent と D3DPERF_EndEvent は釣り合いに関わらず -1、
//! D3DPERF_QueryRepeatFrame と D3DPERF_GetStatus は D3DPERF_SetOptions の後でも 0。プロセスで最初の D3DPERF_EndEvent は
//! 計測の道具を探して最後のエラーを ERROR_MOD_NOT_FOUND にし、その後のどの関数も最後のエラーを変えない。

use crate::guest::Va;
use crate::win::args::{Color, Flags};
use super::D3d9;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 計測の印の関数。
pub static APIS: [Api; 8] = [
    api!(D3d9, "D3DPERF_BeginEvent", typed begin_event),
    api!(D3d9, "D3DPERF_EndEvent", typed end_event),
    api!(D3d9, "D3DPERF_GetStatus", typed get_status),
    api!(D3d9, "D3DPERF_QueryRepeatFrame", typed query_repeat_frame),
    api!(D3d9, "D3DPERF_SetMarker", typed set_marker),
    api!(D3d9, "D3DPERF_SetOptions", typed set_options),
    api!(D3d9, "D3DPERF_SetRegion", typed set_region),
    api!(D3d9, "DebugSetMute", typed debug_set_mute),
];

/// 印の段の無いことを表す答え。
const NO_LEVEL: u32 = u32::MAX;

/// 計測の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// D3DPERF_BeginEvent。
    Begin,
    /// D3DPERF_EndEvent。
    End,
    /// D3DPERF_GetStatus・D3DPERF_QueryRepeatFrame・D3DPERF_SetMarker・D3DPERF_SetOptions・D3DPERF_SetRegion。
    Other,
    /// DebugSetMute (デバッグの版でない d3d9.dll は何も出力しないので、黙らせるものは無い)。
    Mute,
}

impl Mark {
    /// 答えと、計測の道具を初めて探すか。`sought` は D3DPERF_EndEvent がもう探したか。
    ///
    /// # 契約
    /// - 拒む: 探す前の、D3DPERF_EndEvent と DebugSetMute でない関数なら `None`
    /// - 後: 印の始まりと終わりは -1、他は 0。初めて探すのは最初の D3DPERF_EndEvent だけ @kani(d3d9_marker_answers) @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの組も (分けるだけ)
    const fn answer(self, sought: bool) -> Option<(u32, bool)> {
        let value = match self {
            Mark::End => return Some((NO_LEVEL, !sought)),
            Mark::Mute => return Some((0, false)),
            Mark::Begin => NO_LEVEL,
            Mark::Other => 0,
        };
        if sought { Some((value, false)) } else { None }
    }
}

/// 計測の関数 `api` の答え。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものか、最後のエラーを書けなければ `End`
/// - 後: [`Mark::answer`] の値。初めて探せば最後のエラーは ERROR_MOD_NOT_FOUND @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探したことを覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Mark) -> Result<Reply, End>)]
fn marked(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, mark: Mark) -> Result<Reply, End> {
    let (value, seeks) = mark.answer(ctx.dll().tool_sought).ok_or(unsupported(api, D3d9Case::FirstMarker))?;
    if seeks {
        ctx.dll_mut().tool_sought = true;
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    }
    Ok(Reply::Return(value))
}

/// D3DPERF_EndEvent。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: -1。プロセスで最初なら最後のエラーは ERROR_MOD_NOT_FOUND @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn end_event(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_EndEvent", Mark::End)
}

/// D3DPERF_BeginEvent。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: -1 @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (Color, Va)) -> Result<Reply, End>)]
fn begin_event(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (Color, Va)) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_BeginEvent", Mark::Begin)
}

/// D3DPERF_GetStatus。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 0 (計測の道具は無い) @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn get_status(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_GetStatus", Mark::Other)
}

/// D3DPERF_QueryRepeatFrame。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: FALSE @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn query_repeat_frame(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_QueryRepeatFrame", Mark::Other)
}

/// D3DPERF_SetMarker。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (Color, Va)) -> Result<Reply, End>)]
fn set_marker(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (Color, Va)) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_SetMarker", Mark::Other)
}

/// D3DPERF_SetOptions。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (Flags,)) -> Result<Reply, End>)]
fn set_options(ctx: &mut Ctx<'_, '_, D3d9>, (_options,): (Flags,)) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_SetOptions", Mark::Other)
}

/// D3DPERF_SetRegion。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (Color, Va)) -> Result<Reply, End>)]
fn set_region(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (Color, Va)) -> Result<Reply, End> {
    marked(ctx, "D3DPERF_SetRegion", Mark::Other)
}

/// DebugSetMute。
///
/// # 契約
/// - 拒む: [`marked`] が止まれば `End` (黙らせる問いは [`Mark::answer`] がいつも答える)
/// - 後: 何も起こさず、最後のエラーも変えない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`marked`] が途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn debug_set_mute(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    marked(ctx, "DebugSetMute", Mark::Mute)
}
