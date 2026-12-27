//! ソケットの名前と中身の問い合わせ。

use sake_num::{Absent, OrAbsent as _};

use crate::{Answer, Failure, Files, Refusal};

impl<S: crate::store::Store> Files<S> {
    /// つながったソケットに届いている内容を写す。読んだことにはしない (`MSG_PEEK`)。
    ///
    /// # 契約
    /// - 拒む: つながったソケットでなければ `Refusal::Invalid`、他は読むのと同じ
    /// - 後: 写した長さ @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn peek(&self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        let id = self.table.paired(fd).ok_or(Failure::Refused(Refusal::Invalid))?;
        Ok(self.table.pairs().peek(id, out)?)
    }

    /// 待ち受けているソケットの記述子か。
    #[must_use]
    pub fn listening(&self, fd: i32) -> bool {
        self.socket_number(fd).or_else(|_| self.internet_number(fd)).is_ok_and(|id| self.table.listening(id))
    }

    /// ソケットの名前 (`sockaddr_un` の種類より後ろ)。無ければ空。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: ファイルの名前は終わりの 0 まで、ファイルの無い名前は始めの 0 から @test(processes_behave_like_linux)
    pub fn socket_name(&self, fd: i32) -> Answer<Vec<u8>> {
        let id = self.socket_number(fd)?;
        Ok(self.table.bound(id).map(|bound| bound.path.clone()).absent(Absent::Unset, Vec::new()))
    }

    /// 相手の名前。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、つながったことが無ければ `Refusal::NotConnected`
    /// - 後: 相手が閉じた後は、閉じたときの名前 @test(processes_behave_like_linux)
    pub fn peer_name(&self, fd: i32) -> Answer<Vec<u8>> {
        let id = self.socket_number(fd)?;
        self.table.peer_name(id).ok_or(Failure::Refused(Refusal::NotConnected))
    }
}
