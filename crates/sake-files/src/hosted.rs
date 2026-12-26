//! ホストの相手: ゲストのプロセスでない側が、名前で待ち受けて、受け付けた接続を読み書きする。
//!
//! どの OS の層にも依らない。ゲストは自分の OS の呼び出しでつなぎ、ホストは [`HostListener`] と [`HostSocket`] で答える。
//! ホストの送りは持てる量に数えない (ゲストから見えるのは、届く内容の順番だけ)。

use crate::bound::SocketName;
use crate::shown::SocketKind;
use crate::store::Store;
use crate::{Answer, Failure, Files, Refusal};

/// ホストが待ち受けている名前。閉じると使えなくなる。
#[derive(Debug, PartialEq, Eq)]
pub struct HostListener(u64);

/// ホストが受け付けた接続。閉じると使えなくなる。
#[derive(Debug, PartialEq, Eq)]
pub struct HostSocket(u64);

impl<S: Store> Files<S> {
    /// `name` で流れの接続を待ち受ける。
    ///
    /// # 契約
    /// - 拒む: 名前を付けられなければ [`Files::bind`] と同じ
    /// - 後: ゲストの `connect` はこの名前の列に入る @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table, self.tree
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ
    ///
    /// 篩型で絞らない: 名前はどのバイト列でも
    pub fn host_listen(&mut self, name: SocketName<'_>) -> Answer<HostListener> {
        let id = self.table.hosted_socket(SocketKind::Stream)?;
        if let Err(failure) = self.bind_socket(id, name) {
            self.host_leave(id)?;
            return Err(failure);
        }
        self.table.listen(id, u32::MAX);
        Ok(HostListener(id))
    }

    /// 待っている接続を一つ受け付ける。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 受け付けた接続 @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 受け付けの列はどの長さでも
    pub fn host_accept(&mut self, listener: &HostListener) -> Answer<Option<HostSocket>> {
        Ok(self.table.host_accept(listener.0)?.map(HostSocket))
    }

    /// 届いている内容を読む。
    ///
    /// # 契約
    /// - 拒む: 何も無くて相手が開いていれば `Refusal::WouldBlock`、読み残して閉じられていれば `Refusal::ConnectionReset`
    /// - 後: 読んだ長さ。相手が閉じて何も無ければ 0 @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn host_receive(&mut self, socket: &HostSocket, out: &mut [u8]) -> Answer<usize> {
        Ok(self.table.pairs_mut().take(socket.0, out)?)
    }

    /// 相手へ送る。
    ///
    /// # 契約
    /// - 拒む: 相手が閉じるか受けなければ `Refusal::NoReader`
    /// - 後: 相手の列の後ろに入る @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 内容はどれでも
    pub fn host_send(&mut self, socket: &HostSocket, data: &[u8]) -> Answer<()> {
        Ok(self.table.pairs_mut().deliver(socket.0, data)?)
    }

    /// 接続を閉じる。
    ///
    /// # 契約
    /// - 後: ゲストは届いた内容の後に終わりを読む @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table, self.tree, self.store
    ///
    /// 篩型で絞らない: 接続はどれでも
    pub fn host_close(&mut self, socket: HostSocket) -> Answer<()> {
        self.host_leave(socket.0)
    }

    /// 待ち受けをやめる。受け付けを待つ接続は切れる。
    ///
    /// # 契約
    /// - 後: 名前への `connect` は断られる @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self.table, self.tree, self.store
    ///
    /// 篩型で絞らない: 名前はどれでも
    pub fn host_unlisten(&mut self, listener: HostListener) -> Answer<()> {
        self.host_leave(listener.0)
    }

    /// ホストの相手がいるか。
    #[must_use]
    pub const fn hosting(&self) -> bool {
        self.table.hosting()
    }

    fn host_leave(&mut self, id: u64) -> Answer<()> {
        if !self.table.hosted_leave(id) {
            return Err(Failure::Refused(Refusal::BadDescriptor));
        }
        self.discard_released()
    }
}

#[cfg(test)]
mod tests;
