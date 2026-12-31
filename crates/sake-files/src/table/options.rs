//! ソケットに頼んだ、確かめと TCP の設定。

use crate::Answer;

use super::Table;
use super::kinds::TcpOptions;

impl Table {
    /// ソケット `fd` が相手の確かめを頼んでいるか。
    pub(crate) fn keepalive(&self, fd: i32) -> Answer<bool> {
        self.socket_of(fd).map(|socket| socket.keepalive)
    }

    /// 相手の確かめの頼みを変える。
    pub(crate) fn set_keepalive(&mut self, fd: i32, keepalive: bool) -> Answer<()> {
        self.socket_of_mut(fd)?.keepalive = keepalive;
        self.touch();
        Ok(())
    }

    /// ソケット `fd` の TCP の設定。
    pub(crate) fn tcp_options(&self, fd: i32) -> Answer<TcpOptions> {
        self.socket_of(fd).map(|socket| socket.tcp)
    }

    /// TCP の設定を変える。
    pub(crate) fn set_tcp_options(&mut self, fd: i32, options: TcpOptions) -> Answer<()> {
        self.socket_of_mut(fd)?.tcp = options;
        self.touch();
        Ok(())
    }
}
