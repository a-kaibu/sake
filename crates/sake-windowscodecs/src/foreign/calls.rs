//! ゲストの源のメソッドを呼ぶ。

use super::*;
use core::ops::ControlFlow;
use sake::win::step::concluded;
use sake_winapi::step::Step as Outcome;
use sake_winapi::invoke::{Argument, Invoke};

/// ゲストの呼び出しの頼み `invoke` を、戻ったら `next` を続けて呼ぶ。
///
/// # 契約
/// - 後: 呼び出しの答え @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの続きを積むために借りる
pub(crate) fn called(ctx: &mut Ctx<'_, '_, Windowscodecs>, invoke: Invoke, next: &crate::Next) -> Reply {
    sake::win::leaf::call(ctx, invoke.target, passed(invoke.args), next)
}

/// 頼みの引数を呼び出しの引数にする。
///
/// # 契約
/// - 後: 同じ並び @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wicgifdemand::the_default_host_matches_windows)
pub(crate) fn passed(args: Vec<Argument>) -> Vec<Arg> {
    args.into_iter()
        .map(|argument| match argument {
            Argument::Value(value) => Arg::Value(value),
            Argument::LongPtr(value) => Arg::Exact(value),
            Argument::Block(bytes) => Arg::Block(bytes),
            Argument::Double(value) => Arg::Double(value),
        })
        .collect()
}

/// ゲストの呼び出しの頼み `invoke` を、戻ったら `step` を続けて呼ぶ。
///
/// # 契約
/// - 後: 呼び出しの答え @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの続きを積むために借りる
pub(super) fn invoked(ctx: &mut Ctx<'_, '_, Windowscodecs>, invoke: Invoke, step: Step) -> Reply {
    called(ctx, invoke, &crate::Next::Source(step))
}

/// 進み `step` の次の頼み。呼び出しが終わったか止まったら、その答え。
///
/// # 契約
/// - 拒む: 止まり方を `api` の答えにできなければ `End`
/// - 後: 頼みと続きか、呼び出しの答え @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 止まった位置の例外を作る
pub(crate) fn pending<W, N>(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, step: Result<Outcome<W, N>, sake_winapi::step::Halt>) -> Result<ControlFlow<Reply, (W, N)>, Halt> {
    let outcome = match step {
        Ok(Outcome::Ask(wanted, next)) => return Ok(ControlFlow::Continue((wanted, next))),
        Ok(Outcome::Done(answer)) => Ok(answer),
        Err(halt) => Err(halt),
    };
    Ok(ControlFlow::Break(concluded(ctx, api, outcome)?))
}
