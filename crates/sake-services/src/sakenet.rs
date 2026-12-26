//! 機械の中の通信の表。全てのプロセスで一つで、ws2_32 が自分の状態の隣で借りる。ゲストが呼ぶ関数は持たない。

use kome::ProcessId;
use sake::win::api::Api;
use sake::win::handles::SocketKey;
use sake_net_core::winsock::Machine;
use sake_save::Save;

sake::win::leaf::leaf!(Sakenet, Sakenet);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[];

/// 通信の表。
#[derive(Debug, Default, Save)]
pub struct Sakenet {
    #[save(1)]
    pub(crate) machine: Machine<(ProcessId, SocketKey)>,
}

impl Sakenet {
    /// ソケット `owner` を閉じる。
    pub fn closed(&mut self, owner: (ProcessId, SocketKey)) {
        self.machine.close(owner);
    }

    /// プロセス `process` のソケットを全て閉じる。
    pub fn ended(&mut self, process: ProcessId) {
        self.machine.close_where(|(owner, _)| owner == process);
    }
}
