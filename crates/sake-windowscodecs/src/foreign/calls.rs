//! ゲストの源のメソッドを呼ぶ。

use super::*;
use sake_winapi::invoke::{Argument, Invoke};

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
