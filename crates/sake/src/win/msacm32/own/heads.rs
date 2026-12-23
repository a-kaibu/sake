//! 足した駆動部の流れの関数: 大きさ、頭の用意と下ろすこと、変換、閉じること。引数の検めは [`crate::win::msacm32::stream`] が済ませている。

use super::flow::Head;
use super::run::{Operation, start};
use super::{Begun, Buffers, Ctx, End, OwnFlow, Msacm32, Reply};

impl OwnFlow {
    /// 用意したままの頭があるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真 @test(sake::guests acmuser::the_default_host_matches_windows)
    pub(in crate::win::msacm32) const fn holds(&self) -> bool {
        !self.prepared.is_empty()
    }

    /// 番地 `at` の頭を用意したときの元と先。
    ///
    /// # 契約
    /// - 拒む: 用意したままの頭でなければ `None`
    /// - 後: 用意したときの元と先 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Buffers>)]
    pub(in crate::win::msacm32) fn head(&self, at: u32) -> Option<Buffers> {
        self.prepared.get(&at).copied()
    }
}

/// 足した駆動部の流れ `handle`。
///
/// # 契約
/// - 拒む: 足した駆動部の流れでなければ `None`
/// - 後: 開いた流れ @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
#[flux_rs::spec(fn(&Ctx<Msacm32>, u32) -> Option<Begun>)]
fn begun(ctx: &Ctx<'_, '_, Msacm32>, handle: u32) -> Option<Begun> {
    ctx.dll().flows.get(&handle).map(|flow| flow.begun)
}

/// 足した駆動部の流れなら、手順 `operation` を始める。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は手順の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, _) -> Result<Option<Reply>, End>)]
fn on<F: FnOnce(Begun) -> Operation>(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, operation: F) -> Result<Option<Reply>, End> {
    let Some(begun) = begun(ctx, handle) else { return Ok(None) };
    start(ctx, api, operation(begun)).map(Some)
}

/// acmStreamClose。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::end`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<Option<Reply>, End>)]
pub(in crate::win::msacm32) fn end(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32) -> Result<Option<Reply>, End> {
    on(ctx, api, handle, |begun| Operation::End { handle, begun })
}

/// acmStreamSize。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::size`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (駆動部が決める)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, bool, u32) -> Result<Option<Reply>, End>)]
pub(in crate::win::msacm32) fn size(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, bytes: u32, back: bool, out: u32) -> Result<Option<Reply>, End> {
    on(ctx, api, handle, |begun| Operation::Size { begun, bytes, back, out })
}

/// acmStreamPrepareHeader。`head` は頭の印と元と先。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::prepare`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (駆動部が決める)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, (u32, Buffers)) -> Result<Option<Reply>, End>)]
pub(in crate::win::msacm32) fn prepare(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, at: u32, (status, buffers): (u32, Buffers)) -> Result<Option<Reply>, End> {
    on(ctx, api, handle, |begun| Operation::Prepare { handle, begun, head: Head { at, status, buffers } })
}

/// acmStreamUnprepareHeader。`before` は用意したときの元と先。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::unprepare`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (駆動部が決める)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, (u32, Buffers), Buffers) -> Result<Option<Reply>, End>)]
pub(in crate::win::msacm32) fn unprepare(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, at: u32, (status, buffers): (u32, Buffers), before: Buffers) -> Result<Option<Reply>, End> {
    on(ctx, api, handle, |begun| Operation::Unprepare { handle, begun, head: Head { at, status, buffers }, before })
}

/// acmStreamConvert。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の流れでなければ `None`、他は [`super::flow::convert`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (駆動部が決める)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, (u32, Buffers), u32) -> Result<Option<Reply>, End>)]
pub(in crate::win::msacm32) fn convert(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, at: u32, (status, buffers): (u32, Buffers), flags: u32) -> Result<Option<Reply>, End> {
    on(ctx, api, handle, |begun| Operation::Convert { begun, head: Head { at, status, buffers }, flags })
}
