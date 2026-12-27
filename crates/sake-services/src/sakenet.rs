//! 機械の中の通信の表。全てのプロセスで一つで、ws2_32 が自分の状態の隣で借りる。ゲストが呼ぶ関数は持たない。

use kome::{ObjectId, ProcessId, ThreadId};
use sake::win::api::Api;
use sake::win::handles::SocketKey;
use sake::win::leaf::Bell;
use sake_ordered::BTreeMap;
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
    /// ソケットの呼び出しで止まっているスレッドの鈴。表が変わるたびに全て鳴らし、起きたスレッドが確かめ直す。
    #[save(2, absent = BTreeMap::new())]
    pub(crate) blocked: BTreeMap<(ProcessId, ThreadId), ObjectId>,
}

impl Sakenet {
    /// 通信の表。機械の外との通信を運ぶ呼ぶ側が使う。
    pub const fn wire(&mut self) -> &mut Machine<(ProcessId, SocketKey)> {
        &mut self.machine
    }

    /// 止まっているスレッドの全ての鈴。表を変えたら鳴らす。
    #[must_use]
    pub fn bells(&self) -> Vec<Bell> {
        self.blocked.iter().map(|(&(process, _), &object)| Bell { process, object }).collect()
    }

    /// ソケット `owner` を閉じ、鳴らす鈴を返す。
    pub fn closed(&mut self, owner: (ProcessId, SocketKey)) -> Vec<Bell> {
        self.machine.close(owner);
        self.bells()
    }

    /// プロセス `process` のソケットを全て閉じ、鳴らす鈴を返す。
    pub fn ended(&mut self, process: ProcessId) -> Vec<Bell> {
        self.machine.close_where(|(owner, _)| owner == process);
        self.blocked.retain(|&(owner, _), _| owner != process);
        self.bells()
    }

    /// プロセスは生きたまま、`process` のソケットを全て閉じる (最後の WSACleanup)。
    pub(crate) fn cleaned(&mut self, process: ProcessId) -> Vec<Bell> {
        self.machine.close_where(|(owner, _)| owner == process);
        self.bells()
    }
}
