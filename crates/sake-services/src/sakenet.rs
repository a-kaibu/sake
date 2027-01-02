//! 機械の中の通信の表。全てのプロセスで一つで、ws2_32 が自分の状態の隣で借りる。ゲストが呼ぶ関数は持たない。

use core::fmt::Debug;

use kome::{Deadline, Instant, ObjectId, ProcessId, ThreadId, WaitMode};
use sake::end::End;
use sake::win::ctx::{Ctx, DllState};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::wait::{Signals, Wait, Woken};
use sake::win::api::Api;
use sake::win::handles::NetOwner;
use sake::win::leaf::Bell;
use sake_ordered::BTreeMap;
use sake_net_core::winsock::Machine;
use sake_save::Save;
use sake_wininet_core::auth::Vault;
use sake_wininet_core::cookie::Jar;
use sake_wininet_core::http::cache::Cache;

sake::win::leaf::leaf!(Sakenet, Sakenet);

/// wininet が借りる、通信の表と覚え。
pub(crate) struct Web<'a> {
    pub(crate) machine: &'a mut Machine<NetOwner>,
    pub(crate) jar: &'a mut Jar,
    pub(crate) vault: &'a mut Vault,
    pub(crate) cache: &'a mut Cache,
}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[];

/// 通信の表。
#[derive(Debug, Default, Save)]
pub struct Sakenet {
    pub(crate) machine: Machine<NetOwner>,
    /// wininet の Cookie の保管庫。
    pub(crate) jar: Jar,
    /// wininet の認証の覚え。
    vault: Vault,
    /// wininet の URL キャッシュ。
    cache: Cache,
    /// ソケットの呼び出しで止まっているスレッドの鈴。表が変わるたびに全て鳴らし、起きたスレッドが確かめ直す。
    pub(crate) blocked: BTreeMap<(ProcessId, ThreadId), ObjectId>,
}

impl Sakenet {
    /// 通信の表。機械の外との通信を運ぶ呼ぶ側が使う。
    pub const fn wire(&mut self) -> &mut Machine<NetOwner> {
        &mut self.machine
    }

    /// 止まっているスレッドの全ての鈴。表を変えたら鳴らす。
    #[must_use]
    pub fn bells(&mut self) -> Vec<Bell> {
        let mut bells: Vec<Bell> = self.blocked.iter().map(|(&(process, _), &object)| Bell { process, object }).collect();
        bells.extend(self.machine.take_signals().into_iter().map(|target| Bell { process: target.process, object: target.object }));
        bells
    }

    /// ソケット `owner` を閉じ、鳴らす鈴を返す。
    pub fn closed(&mut self, owner: NetOwner) -> Vec<Bell> {
        self.machine.close(owner);
        self.bells()
    }

    /// 通信の表と、wininet の機械に一つの覚えを同時に。
    pub(crate) const fn web(&mut self) -> Web<'_> {
        Web { machine: &mut self.machine, jar: &mut self.jar, vault: &mut self.vault, cache: &mut self.cache }
    }

    /// プロセス `process` のソケットを全て閉じ、鳴らす鈴を返す。
    pub fn ended(&mut self, process: ProcessId) -> Vec<Bell> {
        self.machine.close_where(|owner| owner.process() == process);
        self.machine.event_ended(process);
        self.jar.ended(process);
        self.vault.ended(process);
        self.cache.ended(process);
        self.blocked.retain(|&(owner, _), _| owner != process);
        self.bells()
    }

    /// プロセスは生きたまま、`process` のソケットを全て閉じる (最後の WSACleanup)。
    pub(crate) fn cleaned(&mut self, process: ProcessId) -> Vec<Bell> {
        self.machine.close_where(|owner| matches!(owner, NetOwner::Guest(held, _) if held == process));
        self.bells()
    }
}

/// 通信の表を変えるのを待つスレッドを、鈴 `bell` と期限 `deadline` で止める。
pub(crate) fn park<D, N>(ctx: &mut Ctx<'_, '_, D>, (bell, deadline): (ObjectId, Option<u64>), keep: Keep<N>) -> Result<Carried<(), N>, End>
where
    D: DllState<Side = Sakenet>,
    N: Save + Clone + Debug + 'static,
{
    let (thread, process) = (ctx.thread(), ctx.process());
    let (_, net, _) = ctx.neighbours();
    net.blocked.insert((process, thread), bell);
    let deadline = deadline.map(|at| Deadline::At(Instant::from_nanos(at))).absent(Absent::Unset, Deadline::Never);
    let wait = Wait { signals: Signals::One(bell), mode: WaitMode::Any, deadline, alertable: false };
    Ok(match wait.carry(ctx, keep)? {
        Carried::Now(_, keep) => Carried::Now((), keep),
        Carried::Later(reply) => Carried::Later(reply),
    })
}

/// 鈴を待つ続きに届いた知らせ。
pub(crate) fn rung(arrived: Arrived<'_>) -> Result<(), End> {
    match arrived.woken()? {
        Woken::Signaled(_) | Woken::TimedOut => Ok(()),
        Woken::All | Woken::Alerted | Woken::Refused => Err(state("鈴を待つ続きに、別の知らせが届いた")),
    }
}
