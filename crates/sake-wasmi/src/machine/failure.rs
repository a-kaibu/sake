//! 動かせなかった理由。

use super::*;

/// 中断して答えるメモリのアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Access<A> {
    /// 読み出しか (偽なら書き込み)。
    pub(crate) load: bool,
    /// 番地。
    pub(crate) addr: A,
    /// バイト数。
    pub(crate) len: u32,
}

impl<A: fmt::Debug> fmt::Display for Access<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:x?} {}", if self.load { "load" } else { "store" }, self.addr, self.len)
    }
}

impl<A: fmt::Debug> core::error::Error for Access<A> {}

impl<A: fmt::Debug + Send + Sync + 'static> wasmi::errors::HostError for Access<A> {}

/// 実行器の失敗。
#[derive(Debug)]
pub enum Failure {
    /// wasmi の失敗 (読み込み・実行の中のトラップ)。
    Wasmi(Error),
    /// import の呼び出しが約束に合わない。
    BadCall(BadCall),
    /// 状態の記憶が読めない。
    State,
    /// つなぎの表の欄を空にできなかった。
    Unlink,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure::Wasmi(error)
    }
}

impl From<wasmi::errors::LinkerError> for Failure {
    fn from(error: wasmi::errors::LinkerError) -> Failure {
        Failure::Wasmi(Error::from(error))
    }
}

/// `bus` の速い経路の表 (領域が `region_at` から始まる、写せるものだけ) と、その全てを写した後の覚え。
pub(super) fn shown<A, P, B: Backing<A, P>>(bus: &B, region_at: u32) -> (Option<Fast<'_>>, Copied) {
    let ours = bus.fast().filter(|fast| fast.table.slots() == TLB_SLOTS && fast.region == region_at);
    let copied = ours.map_or(Copied::Never, |fast| Copied::Table { space: bus.space(), addr: fast.table.host_addr(), epoch: fast.table.epoch() });
    (ours, copied)
}
