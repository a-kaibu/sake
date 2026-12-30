//! 足した駆動部の流れの関数: 大きさ、頭の用意と下ろすこと、変換、閉じること。引数の検めは [`crate::stream`] が済ませている。

use sake_msacm32_core::drivers::StreamHead;
use super::run::{Operation, start};
use super::{Begun, Buffers, Ctx, End, Msacm32, Reply};

/// 足した駆動部の流れ `handle`。
///
/// # 契約
/// - 拒む: 足した駆動部の流れでなければ `None`
/// - 後: 開いた流れ @test(sake::guests acmuser::the_default_host_matches_windows)
fn begun(ctx: &Ctx<'_, '_, Msacm32>, handle: u32) -> Option<Begun> {
    ctx.dll().handles.flows.get(&handle).map(|flow| flow.begun)
}

/// 足した駆動部の流れなら、手順 `operation` を始める。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は手順の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, _) -> Result<Option<Reply>, End>)]
fn on<F: FnOnce(Begun) -> Operation>(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, operation: F) -> Result<Option<Reply>, End> {
    let Some(begun) = begun(ctx, handle) else { return Ok(None) };
    start(ctx, operation(begun)).map(Some)
}

/// acmStreamClose。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::end`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32) -> Result<Option<Reply>, End>)]
pub(in crate) fn end(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32) -> Result<Option<Reply>, End> {
    on(ctx, handle, |begun| Operation::End { handle, begun })
}

/// acmStreamSize。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::size`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, bool, u32) -> Result<Option<Reply>, End>)]
pub(in crate) fn size(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, bytes: u32, back: bool, out: u32) -> Result<Option<Reply>, End> {
    on(ctx, handle, |begun| Operation::Size { begun, bytes, back, out })
}

/// acmStreamPrepareHeader。`head` は頭の印と元と先。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::prepare`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, (u32, Buffers)) -> Result<Option<Reply>, End>)]
pub(in crate) fn prepare(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, at: u32, (status, buffers): (u32, Buffers)) -> Result<Option<Reply>, End> {
    on(ctx, handle, |begun| Operation::Prepare { handle, begun, head: StreamHead { at, status, buffers } })
}

/// acmStreamUnprepareHeader。`before` は用意したときの元と先。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::unprepare`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, (u32, Buffers), Buffers) -> Result<Option<Reply>, End>)]
pub(in crate) fn unprepare(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, at: u32, (status, buffers): (u32, Buffers), before: Buffers) -> Result<Option<Reply>, End> {
    on(ctx, handle, |begun| Operation::Unprepare { handle, begun, head: StreamHead { at, status, buffers }, before })
}

/// acmStreamConvert。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::convert`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, (u32, Buffers), u32) -> Result<Option<Reply>, End>)]
pub(in crate) fn convert(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, at: u32, (status, buffers): (u32, Buffers), flags: u32) -> Result<Option<Reply>, End> {
    on(ctx, handle, |begun| Operation::Convert { begun, head: StreamHead { at, status, buffers }, flags })
}
