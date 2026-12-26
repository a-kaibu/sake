//! 機械の外との流れ (TCP)。ゲストの `connect` を [`Outbound::dials`] に並べ、ホストがつないで内容を運ぶ。
//!
//! ホストは自分の通信の手段を持つ呼ぶ側で、ここは通信をしない。どの OS の層にも依らない。
//! 引き受けていなければ ([`Wire::open`] を呼ばなければ)、外への `connect` はネットワークに届かないで失敗する。

use sake_net_core::inet::Endpoint;
use sake_net_core::inet::attempts::Unreached;
use sake_net_core::inet::outbound::{Outbound, Stalled};
use sake_net_core::local::Shut;

use crate::store::Store;
use crate::{Failure, Files, Refusal};

/// 外との通信を運ぶ呼ぶ側の口。
pub struct Wire<'a, S: Store>(&'a mut Files<S>);

/// 返事を待つ接続。返事をすると使えなくなる。
#[derive(Debug, PartialEq, Eq)]
pub struct Dialer(u64);

/// 外の相手との接続の、ホストが持つ端。閉じると使えなくなる。
#[derive(Debug, PartialEq, Eq)]
pub struct RemoteSocket(u64);

impl<S: Store> Files<S> {
    /// 外との通信の口。
    pub const fn wire(&mut self) -> Wire<'_, S> {
        Wire(self)
    }

    /// 外との接続があり、呼ぶ側の働きで進みうるか。
    #[must_use]
    pub fn networking(&self) -> bool {
        self.table.networking()
    }
}

impl<S: Store> Wire<'_, S> {
    /// 外へのつなぎを引き受ける。
    pub const fn open(&mut self) {
        self.0.table.open_network();
    }
}

/// 引き受けていない口への断りと、内部の食い違いを分ける。
const fn stalled(failure: Failure) -> Stalled {
    match failure {
        Failure::Refused(Refusal::WouldBlock) => Stalled::Later,
        Failure::Refused(Refusal::ConnectionReset | Refusal::NoReader) => Stalled::Gone,
        Failure::Broken(what) => Stalled::Broken(what),
        Failure::Refused(_) | Failure::Unmeasured(_) | Failure::Unnamed(_) => Stalled::Broken("外の接続の口"),
    }
}

/// # 契約
/// - 後: [`Outbound::dials`](Outbound::dials) は同じ接続を一度だけ返し、返事と内容はゲストの `AF_INET` のソケットに届く @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes) @test(sake-files remote::tests::a_failed_dial_is_told)
impl<S: Store> Outbound for Wire<'_, S> {
    type Dialer = Dialer;
    type Socket = RemoteSocket;

    fn networking(&self) -> bool {
        self.0.networking()
    }

    fn dials(&mut self) -> Vec<(Dialer, Endpoint)> {
        self.0.table.attempts_mut().ask().into_iter().map(|(id, to)| (Dialer(id), to)).collect()
    }

    fn dialled(&mut self, dialer: Dialer, local: Endpoint) -> Result<Option<RemoteSocket>, Stalled> {
        Ok(self.0.table.remote_join(dialer.0, local).map_err(stalled)?.map(RemoteSocket))
    }

    fn unreached(&mut self, dialer: Dialer, why: Unreached) {
        self.0.table.remote_fail(dialer.0, why);
    }

    fn receive(&mut self, socket: &RemoteSocket, out: &mut [u8]) -> Result<usize, Stalled> {
        self.0.table.streams_mut().take(socket.0, out).map_err(|trouble| stalled(trouble.into()))
    }

    fn send(&mut self, socket: &RemoteSocket, data: &[u8]) -> Result<usize, Stalled> {
        let sent = self.0.table.streams_mut().send(socket.0, data).map_err(|trouble| stalled(trouble.into()))?;
        if let Some(peer) = self.0.table.streams().refused_by(socket.0) {
            self.0.table.ports_mut().forget_remnant(peer);
        }
        Ok(sent)
    }

    fn finish(&mut self, socket: &RemoteSocket) -> Result<(), Stalled> {
        self.0.table.streams_mut().shutdown(socket.0, Shut { read: false, write: true }).map_err(|trouble| stalled(trouble.into()))?;
        if let Some(peer) = self.0.table.streams().peer(socket.0) {
            self.0.table.finish_arrived(peer);
        }
        Ok(())
    }

    fn close(&mut self, socket: RemoteSocket) {
        self.0.table.remote_leave(socket.0);
    }

    fn reset(&mut self, socket: RemoteSocket) {
        self.0.table.remote_abort(socket.0);
    }
}

#[cfg(test)]
mod tests;
