//! ゲストの源のメソッドを呼ぶ。

use super::*;
use sake_winapi::invoke::{Argument, Invoke};

/// 源 `source` の `slot` 番目の方法の番地と、this を先頭に足した引数。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 引数の先頭は源 @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn method(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<(u32, Vec<Arg>), Halt> {
    let target = ctx.method_at(ComObject(source), slot)?.map_err(Halt::Answer)?;
    Ok((target, core::iter::once(Arg::Value(source)).chain(args).collect()))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(sake::win::leaf::call(ctx, target, args, &super::super::Next::Source(step)))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn passed(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(Reply::Call(Callback { target, args, then: Then::Result }))
}

/// HRESULT が失敗か。
///
/// # 契約
/// - 後: 最上位のビット @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// WICRect の四つの語のバイト。
///
/// # 契約
/// - 後: X・Y・Width・Height の順の 16 バイト @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) fn rect_bytes(words: [u32; 4]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// ゲストの呼び出しの頼み `invoke` を、戻ったら `step` を続けて呼ぶ。
///
/// # 契約
/// - 後: 呼び出しの答え @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの続きを積むために借りる
pub(super) fn invoked(ctx: &mut Ctx<'_, '_, Windowscodecs>, invoke: Invoke, step: Step) -> Reply {
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Arg::Value(value),
        Argument::LongPtr(value) => Arg::Exact(value),
        Argument::Block(bytes) => Arg::Block(bytes),
    });
    sake::win::leaf::call(ctx, invoke.target, args.collect(), &crate::Next::Source(step))
}
