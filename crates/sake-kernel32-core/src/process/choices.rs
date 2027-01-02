//! プロセスが置いて後で問う小さな選び: ワーキングセットの大きさ、再起動の登録、WOW64 のファイルの置き換えを止めたスレッド、終了の順番。

use sake_ordered::BTreeSet;
use sake_save::Save;

use crate::process::restart::Registration;
use crate::process::shutdown::Shutdown;
use crate::process::working::Limits;

/// プロセスの選び。
#[derive(Debug, Default, Save)]
pub struct Choices {
    /// ワーキングセットの大きさ (SetProcessWorkingSetSize)。
    pub working_set: Limits,
    /// 再起動の登録 (RegisterApplicationRestart)。
    pub restart: Option<Registration>,
    /// WOW64 のファイルの置き換えを止めたスレッド (Wow64DisableWow64FsRedirection)。
    pub unredirected: BTreeSet<kome::ThreadId>,
    /// 終了の順番 (SetProcessShutdownParameters)。
    pub shutdown: Shutdown,
}
