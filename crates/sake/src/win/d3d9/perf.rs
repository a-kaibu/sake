//! 計測の印 (D3DPERF_*) と、デバッグの版の出力の関数 (DebugSetMute)。計測の道具はつながっていないので、印は何も起こさない。
//!
//! Windows 実機 (guest/d3d9perf.golden): D3DPERF_BeginEvent と D3DPERF_EndEvent は釣り合いに関わらず -1、
//! D3DPERF_QueryRepeatFrame と D3DPERF_GetStatus は D3DPERF_SetOptions の後でも 0。プロセスで最初の D3DPERF_EndEvent は
//! 計測の道具を探して最後のエラーを ERROR_MOD_NOT_FOUND にし、その後のどの関数も最後のエラーを変えない。

use super::D3d9;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// 計測の印の関数。
pub static APIS: [Api; 8] = [
    api!(D3d9, "D3DPERF_BeginEvent", begin_event),
    api!(D3d9, "D3DPERF_EndEvent", end_event),
    api!(D3d9, "D3DPERF_GetStatus", get_status),
    api!(D3d9, "D3DPERF_QueryRepeatFrame", query_repeat_frame),
    api!(D3d9, "D3DPERF_SetMarker", set_marker),
    api!(D3d9, "D3DPERF_SetOptions", set_options),
    api!(D3d9, "D3DPERF_SetRegion", set_region),
    api!(D3d9, "DebugSetMute", debug_set_mute),
];

/// 印の段の無いことを表す答え。
const NO_LEVEL: u32 = u32::MAX;

/// D3DPERF_EndEvent でない計測の関数 `api` の答え `value`。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: `value` @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (返すだけ)
#[flux_rs::spec(fn(&Ctx<D3d9>, &str, u32) -> Result<Reply, End>)]
fn untraced(ctx: &Ctx<'_, '_, D3d9>, api: &'static str, value: u32) -> Result<Reply, End> {
    if ctx.dll().tool_sought { Ok(Reply::Return(value)) } else { Err(unsupported(api, D3d9Case::FirstMarker)) }
}

/// D3DPERF_EndEvent。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: -1。プロセスで最初なら最後のエラーは ERROR_MOD_NOT_FOUND @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探したことを覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn end_event(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    if !std::mem::replace(&mut ctx.dll_mut().tool_sought, true) {
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    }
    Ok(Reply::Return(NO_LEVEL))
}

/// D3DPERF_BeginEvent。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: -1 @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
fn begin_event(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (u32, u32)) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_BeginEvent", NO_LEVEL)
}

/// D3DPERF_GetStatus。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 0 (計測の道具は無い) @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn get_status(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_GetStatus", 0)
}

/// D3DPERF_QueryRepeatFrame。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: FALSE @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn query_repeat_frame(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_QueryRepeatFrame", 0)
}

/// D3DPERF_SetMarker。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
fn set_marker(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (u32, u32)) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_SetMarker", 0)
}

/// D3DPERF_SetOptions。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
fn set_options(ctx: &mut Ctx<'_, '_, D3d9>, (_options,): (u32,)) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_SetOptions", 0)
}

/// D3DPERF_SetRegion。
///
/// # 契約
/// - 拒む: D3DPERF_EndEvent が計測の道具を探す前なら `End`
/// - 後: 何も起こさない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (使わない)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
fn set_region(ctx: &mut Ctx<'_, '_, D3d9>, (_color, _name): (u32, u32)) -> Result<Reply, End> {
    untraced(ctx, "D3DPERF_SetRegion", 0)
}

/// DebugSetMute。デバッグの版でない d3d9.dll は何も出力しないので、黙らせるものは無い。
///
/// # 契約
/// - 拒む: なし
/// - 後: 何も起こさず、最後のエラーも変えない @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn debug_set_mute(_ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(0))
}
