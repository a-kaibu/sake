//! 処理の関数が殻へ返す答え。

use super::pending::Pending;
use super::callback;
use crate::end::Exception;

/// 関数の処理の結果。
#[derive(Debug)]
pub enum Reply {
    /// 値を返して呼び出し元へ戻る。
    Return(u32),
    /// x86 の EDX:EAX で 64 ビットの整数を返す。
    Return64(u64),
    /// 単精度の値 (ビットの並び) を x87 の ST(0) で返す。
    ReturnSingle(u32),
    /// スレッドは待機に入った。結果は後で決まる。
    Block(Pending),
    /// スレッドまたはプロセスが終了した。
    Ended,
    /// ゲストの中で例外を起こす。
    Raise(Exception),
    /// ゲストの関数を呼び、戻ったら続きを処理する。
    Call(callback::Callback),
    /// 例外を配るか巻き戻す (RaiseException・RtlUnwind)。
    Seh(sake_kernel32_core::exception::requests::Request),
    /// この記録のファイバーへ切り替える (SwitchToFiber)。
    Fiber(crate::guest::Va),
}

impl Reply {
    /// ゲストへ書いた (読んだ) 結果 `done` の後の答え。触れられなければその例外、触れられれば `reply`。
    ///
    /// # 契約
    /// - 後: `done` が例外なら例外、そうでなければ `reply` @test(sake::guests trialmisc::the_default_host_matches_windows)
    #[must_use]
    pub fn after<T>(done: Result<T, Reply>, reply: Reply) -> Reply {
        match done {
            Ok(_) => reply,
            Err(raised) => raised,
        }
    }
}
