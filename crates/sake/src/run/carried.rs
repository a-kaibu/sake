//! 運び屋の居る、一続きの実行。

use super::*;

/// プログラム `program` を `host` の上で、葉の DLL `leaves` を入れて、終わるまで実行する。import は同じ所の DLL (`program.libraries`) からも探す。
///
/// # 契約
/// - 後: 起動し、終わるまで区切らずに回し、終わり方に依らずホストの資源を返してから結果を返す @test(sake::headless the_default_host_matches_windows)
/// - 順序: 終えてからホストの資源を返し、出力を渡してから結果を返す @test(a_host_failure_and_a_hang_return_every_host_file)
pub fn run_program<L: Leaves, H: Host, X: Executor>(leaves: L, host: &mut H, executor: &mut X, program: Program<'_>, options: Options) -> Outcome {
    let whole = Slice { steps: u64::MAX, wait: Wait::Sleep };
    let stopped = match Runtime::launch(leaves, host, executor, program, options, Delivery::Host) {
        Ok((mut runtime, mut win)) => loop {
            match runtime.pump(&mut win, whole) {
                Ok(Next::Paused(_)) => {}
                Ok(Next::Ended(end)) | Err(end) => break runtime.stop(&mut win, end),
            }
        },
        Err(stopped) => stopped,
    };
    stopped.outcome
}

/// 区切りの間に、機械の外との通信を運ぶ呼ぶ側。外から届くものは時刻が決まっていないので、記録と再生には使わない。
pub trait Courier<L> {
    /// 運べるものを一回運び、起こすスレッドの鈴を返す。何も運べなければ空。
    ///
    /// # Errors
    /// 通信の表の食い違いなら `End`。
    fn carry(&mut self, leaves: &mut L) -> Result<Vec<Bell>, End>;
    /// 外の返事を待てば、実行が進みうるか。
    fn awaiting(&mut self, leaves: &mut L) -> bool;
    /// ゲストが終わった後、送り終えていない内容を運び切る。
    ///
    /// # Errors
    /// 通信の表の食い違いなら `End`。
    fn drain(&mut self, leaves: &mut L) -> Result<(), End>;
}

/// 通信を運ぶ区切りの命令の数。
pub(super) const CARRIED_SLICE: u64 = 1_000_000;

/// 外の返事を待つ間、次に見るまで眠る長さ (ナノ秒)。
pub(super) const CARRIED_NAP: u64 = 1_000_000;

/// [`run_program`] と同じく実行し、区切りごとに `courier` が外との通信を運ぶ。
pub fn run_carried<L: Leaves, H: Host, X: Executor, C: Courier<L>>(leaves: L, host: &mut H, executor: &mut X, program: Program<'_>, options: Options, courier: &mut C) -> Outcome {
    let stopped = match Runtime::launch(leaves, host, executor, program, options, Delivery::Host) {
        Ok((mut runtime, mut win)) => loop {
            match runtime.carried(&mut win, courier) {
                Ok(None) => {}
                Ok(Some(end)) | Err(end) => {
                    // (送り残しを運べなかったことは、終わり方を変える)
                    let (mut stopped, mut leaves) = runtime.stop_keeping(&mut win, end);
                    if let Err(end) = courier.drain(&mut leaves) {
                        stopped.outcome.end = end;
                    }
                    break stopped;
                }
            }
        },
        Err(stopped) => stopped,
    };
    stopped.outcome
}
