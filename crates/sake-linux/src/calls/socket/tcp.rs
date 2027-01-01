//! TCP の階層 (`IPPROTO_TCP`) の設定の読み書き。

use sake_core::host::{Clock, Console, Control};
use sake_files::{Facts, Family, SocketKind};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, TcpSetting};
use super::socket_kind;

use crate::calls::Service;
use crate::calls::files::{done, failure};
use crate::input::Input;
use crate::mman::Failure;

/// internet のソケットが、よその階層を聞かれているか ([`socket::foreign_level`])。
pub(super) const fn foreign(facts: Facts, level: u32) -> bool {
    matches!(facts.family, Family::Internet) && socket::foreign_level(socket_kind(facts.kind), level)
}

/// TCP のソケットでなければ断る。問い合わせのソケットは ENOPROTOOPT、他は `other`。
pub(super) const fn tcp_only(facts: Facts, other: Errno) -> Result<(), Errno> {
    match (facts.family, facts.kind) {
        (Family::Internet, SocketKind::Stream) => Ok(()),
        (Family::Route(_), _) => Err(Errno::NoSuchOption),
        (Family::Internet | Family::Local, _) => Err(other),
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ソケット `fd` の TCP の設定 `option` の値。
    pub(super) fn tcp_setting(&self, fd: i32, option: TcpSetting) -> Result<u32, Failure> {
        let options = self.disk.files.tcp_options(fd).map_err(failure)?;
        Ok(match option {
            TcpSetting::NoDelay => u32::from(options.no_delay),
            TcpSetting::Idle => options.idle_seconds,
            TcpSetting::Interval => options.interval_seconds,
            TcpSetting::Probes => options.probes,
        })
    }

    /// ソケット `fd` の TCP の設定 `option` を、受け付けた値 `value` にする。
    pub(super) fn set_tcp_setting(&mut self, fd: i32, option: TcpSetting, value: u32) -> Result<u64, Failure> {
        let mut options = self.disk.files.tcp_options(fd).map_err(failure)?;
        match option {
            TcpSetting::NoDelay => options.no_delay = value != 0,
            TcpSetting::Idle => options.idle_seconds = value,
            TcpSetting::Interval => options.interval_seconds = value,
            TcpSetting::Probes => options.probes = value,
        }
        done(self.disk.files.set_tcp_options(fd, options))
    }
}
