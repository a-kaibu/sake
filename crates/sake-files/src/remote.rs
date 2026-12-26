//! 機械の外との流れ (TCP)。ゲストの `connect` を [`Wire::dials`] に並べ、ホストがつないで内容を運ぶ。
//!
//! ホストは自分の通信の手段を持つ呼ぶ側で、ここは通信をしない。どの OS の層にも依らない。
//! 引き受けていなければ ([`Wire::open`] を呼ばなければ)、外への `connect` はネットワークに届かないで失敗する。

use sake_net_core::inet::Endpoint;
use sake_net_core::inet::attempts::Unreached;
use sake_net_core::local::Shut;

use crate::store::Store;
use crate::{Answer, Files};

/// 外との通信を運ぶ呼ぶ側の口。
pub struct Wire<'a, S: Store>(&'a mut Files<S>);

/// 返事を待つ接続。返事をすると使えなくなる。
#[derive(Debug, PartialEq, Eq)]
pub struct Dialer(u64);

/// つないでほしい接続。
#[derive(Debug, PartialEq, Eq)]
pub struct Dial {
    /// 返事の相手。
    pub dialer: Dialer,
    /// つなぐ番地。
    pub to: Endpoint,
}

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

    /// 外との接続があり、呼ぶ側の働きで進みうるか ([`Files::networking`])。
    #[must_use]
    pub fn networking(&self) -> bool {
        self.0.networking()
    }

    /// まだ受け取っていない、つないでほしい接続。
    ///
    /// # 契約
    /// - 後: 同じ接続は一度だけ @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数を受け取らない
    pub fn dials(&mut self) -> Vec<Dial> {
        self.0.table.attempts_mut().ask().into_iter().map(|(id, to)| Dial { dialer: Dialer(id), to }).collect()
    }

    /// つながった。`local` はホストの側の送り元。ゲストがもう閉じていれば `None` で、ホストは接続を捨てる。
    ///
    /// # 契約
    /// - 後: ゲストの `connect` は成功する @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番地はどの値でも
    pub fn dialled(&mut self, dialer: Dialer, local: Endpoint) -> Answer<Option<RemoteSocket>> {
        Ok(self.0.table.remote_join(dialer.0, local)?.map(RemoteSocket))
    }

    /// 届かなかった。
    ///
    /// # 契約
    /// - 後: ゲストの `connect` か `SO_ERROR` が `why` で失敗する @test(sake-files remote::tests::a_failed_dial_is_told)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: わけはどれでも
    pub fn unreached(&mut self, dialer: Dialer, why: Unreached) {
        self.0.table.remote_fail(dialer.0, why);
    }

    /// ゲストが送った内容を読む。
    ///
    /// # 契約
    /// - 拒む: 何も無くてゲストが送れれば `Refusal::WouldBlock`、読み残して閉じられていれば `Refusal::ConnectionReset`
    /// - 後: 読んだ長さ。ゲストが送りを終えて何も無ければ 0 @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self.table, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn remote_receive(&mut self, socket: &RemoteSocket, out: &mut [u8]) -> Answer<usize> {
        Ok(self.0.table.streams_mut().take(socket.0, out)?)
    }

    /// 外の相手から届いた内容を、ゲストへ送る。入った長さを返し、残りは呼ぶ側が後で送る。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じていれば `Refusal::NoReader` か `Refusal::ConnectionReset`、一杯なら `Refusal::WouldBlock`
    /// - 後: ゲストが読める @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 内容はどれでも
    pub fn remote_send(&mut self, socket: &RemoteSocket, data: &[u8]) -> Answer<usize> {
        let sent = self.0.table.streams_mut().send(socket.0, data)?;
        if let Some(peer) = self.0.table.streams().refused_by(socket.0) {
            self.0.table.ports_mut().forget_remnant(peer);
        }
        Ok(sent)
    }

    /// 外の相手が送りを終えた (FIN)。
    ///
    /// # 契約
    /// - 後: ゲストは届いた内容の後に終わりを読む @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 接続はどれでも
    pub fn remote_finish(&mut self, socket: &RemoteSocket) -> Answer<()> {
        self.0.table.streams_mut().shutdown(socket.0, Shut { read: false, write: true })?;
        if let Some(peer) = self.0.table.streams().peer(socket.0) {
            self.0.table.finish_arrived(peer);
        }
        Ok(())
    }

    /// 接続を閉じる。
    pub fn remote_close(&mut self, socket: RemoteSocket) {
        self.0.table.remote_leave(socket.0);
    }

    /// 外の相手が切断した (RST)。
    pub fn remote_reset(&mut self, socket: RemoteSocket) {
        self.0.table.remote_abort(socket.0);
    }
}

#[cfg(test)]
mod tests;
