//! 記述子の受け渡し (`SCM_RIGHTS`) の、補助の内容の読み書き。

use super::*;
use crate::end::state;
use sake_files::{Carried, Family, Refusal, SocketKind};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Message};
use crate::calls::files::failure;
use super::Header;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `header` の補助の内容を確かめ、渡す記述子を答える。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、長すぎれば ENOBUFS、合わなければ EINVAL、自分のものでない資格なら EPERM、
    ///   AF_UNIX の外の補助の内容と、特権で他の資格を名乗るのは扱わない使い方
    /// - 後: 渡す記述子の並び @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, &Header) -> Result<Vec<i32>, Failure>)]
    pub(super) fn check_ancillary(&mut self, fd: i32, header: &Header) -> Result<Vec<i32>, Failure> {
        if self.disk.files.socket_facts(fd).map_err(failure)?.family != Family::Local {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        let mut bytes = vec![0; socket::control_length(header.control_length)?];
        if self.memory.copy_in(header.control, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let identity = self.identity();
        let view = self.view();
        let sender = socket::Sender { process: identity.process, user: view.users.seen(identity.user), group: view.groups.seen(identity.group), privileged: identity.superuser() };
        match socket::ancillary(&bytes, self.abi.word(), sender)? {
            socket::Ancillary::Nothing => Ok(Vec::new()),
            socket::Ancillary::Descriptors(fds) => Ok(fds),
            socket::Ancillary::Impersonation => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }

    /// 記述子 `fds` を添えて、流れのソケットへ送る。
    pub(super) fn send_carrying(&mut self, fd: i32, header: &Header, addressed: bool, (message, fds): (Message, &[i32])) -> Result<u64, Failure> {
        // (伝文のソケットと、区切りのあるソケットで渡すのは扱わない使い方)
        if self.disk.files.socket_kind(fd).map_err(failure)? != SocketKind::Stream {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        if addressed {
            return Err(if self.disk.files.socket_piece(fd).is_some() { Errno::AlreadyConnected } else { Errno::NotSupported }.into());
        }
        let Some(piece) = self.disk.files.socket_piece(fd) else { return Err(Errno::NotConnected.into()) };
        let gathered = self.gather(&header.pieces)?;
        let data = self.sendable(fd, gathered, piece, message.quiet)?;
        match self.disk.files.send_carrying(fd, &data, fds) {
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if message.quiet => Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => Err(self.unread()),
            other => other.map(|()| sake_mem::guest::len64(data.len())).map_err(failure),
        }
    }

    /// 届いた記述子を置き場に入るだけ開いて、補助の内容を書く。書いた長さと、入り切らなかったか。
    pub(super) fn hand_over(&mut self, header: &Header, carried: Carried, close_on_exec: bool) -> Result<(u64, bool), Failure> {
        if carried.is_empty() {
            return Ok((0, false));
        }
        let word = self.abi.word();
        let fitting = socket::descriptors_fitting(header.control_length, word);
        // (書けない置き場には記述子を開かない。開く前に、書く長さだけを試す)
        let (_, needed) = socket::rights(&vec![0; fitting.min(socket::MOST_CARRIED)], word, header.control_length);
        let needed = usize::try_from(needed).map_err(|_| state("補助の内容の長さ"))?;
        let writable = self.memory.copy_out(header.control, &vec![0; needed])? == needed;
        let most = if writable { fitting } else { 0 };
        let installed = self.disk.files.install_carried(carried, most, close_on_exec).map_err(failure)?;
        let (bytes, length) = socket::rights(&installed.fds, word, header.control_length);
        self.memory.copy_out(header.control, &bytes)?;
        Ok((length, installed.truncated))
    }
}
