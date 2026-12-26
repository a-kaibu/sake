//! 実行を止める、ゲストの結果でない理由。OS ごとの終わり方は、これを `From` で受け取る。

use kome::Resource;
use sake_core::end::Broken;
use sake_core::host::Control;

/// 実行を止める理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abort {
    /// 実行量の上限に達した。
    StepLimit,
    /// ホストが実行を止めた。
    Halted,
    /// ゲストの結果へ対応づけていない場所で、資源の上限に達した。
    Limit(Resource),
    /// ランタイム内部の障害。
    Broken(Broken),
}

impl From<kome::Error> for Abort {
    fn from(error: kome::Error) -> Abort {
        match error {
            kome::Error::Exhausted(resource) => Abort::Limit(resource),
            kome::Error::Stale(_) | kome::Error::Refused(_) | kome::Error::Foreign | kome::Error::Broken(_) => Abort::Broken(Broken::Kernel(error)),
        }
    }
}

/// 内部の状態の誤り `what` で実行を止める `Abort`。
pub(crate) const fn state(what: &'static str) -> Abort {
    Abort::Broken(Broken::State(what))
}

/// 実行した命令の数と、その上限。
#[derive(Clone, Copy, Debug)]
pub struct Spent {
    /// 実行した命令の数。
    pub steps: u64,
    /// 実行してよい命令の数の上限。
    pub limit: u64,
}

/// あと何個の命令を実行してよいか。
///
/// # 契約
/// - 拒む: ホストが実行を止めていれば `Abort::Halted`、上限に達していれば `Abort::StepLimit` @test(a_run_goes_on_until_the_host_or_the_limit_stops_it)
/// - 後: 上限までの残り (1 以上) @test(a_run_goes_on_until_the_host_or_the_limit_stops_it)
/// - 変える: host
/// - 失敗: 変えうる host — 止めたかを尋ねた後で断る @test(a_run_goes_on_until_the_host_or_the_limit_stops_it)
#[flux_rs::spec(fn<H>(&mut H, Spent) -> Result<u64{v: v > 0}, Abort>)]
pub fn remaining<H: Control>(host: &mut H, Spent { steps, limit }: Spent) -> Result<u64, Abort> {
    if host.halted() {
        return Err(Abort::Halted);
    }
    match limit.checked_sub(steps) {
        Some(left) if left > 0 => Ok(left),
        Some(_) | None => Err(Abort::StepLimit),
    }
}

/// kome の結果を、OS がゲストへ返す資源の上限と、実行を止める失敗に分ける。
pub(crate) fn limited<T>(result: Result<T, kome::Error>) -> Result<Result<T, Resource>, Abort> {
    match result.map_err(Abort::from) {
        Ok(value) => Ok(Ok(value)),
        Err(Abort::Limit(resource)) => Ok(Err(resource)),
        Err(abort @ (Abort::Broken(_) | Abort::StepLimit | Abort::Halted)) => Err(abort),
    }
}
