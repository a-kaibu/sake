//! `AF_NETLINK` の経路の口。問い合わせへの答えは送りの呼び出しの中で積む。

use sake_files::{Process, Reception, Refusal, RouteKind, Shown, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::interface::{self, Command, Layout};
use sake_linux_core::netlink;
use sake_linux_core::socket::{self, Asked, Message};
use sake_mem::guest::len64;

use super::files::{done, failure, shown};
use super::socket::Got;
use super::*;
use crate::abi::Abi;
use crate::end::state;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// socket(2) の `AF_NETLINK`。
    ///
    /// # 契約
    /// - 拒む: 引数が合わなければその理由、経路の口の他の使い方は扱わない使い方、記述子が空いていなければ EMFILE
    /// - 後: 問い合わせのソケットの記述子 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, Asked) -> Result<u64, Failure>)]
    pub(super) fn route_socket(&mut self, asked: Asked) -> Result<u64, Failure> {
        let Some((raw, made)) = socket::route(asked)? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
        let status = if made.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        self.disk.files.route_socket(if raw { RouteKind::Raw } else { RouteKind::Datagram }, status, made.close_on_exec).map(shown).map_err(failure)
    }

    /// ソケットへの口の ioctl(2)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ ENOTTY、IPv4 だけの命令を他のソケットへ出せば ENOTTY、変える命令は特権が無ければ EPERM、
    ///   触れられない番地なら EFAULT、他は [`interface::answer`] の通り
    /// - 後: 尋ねた値を `at` へ書いて 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Command, u64) -> Result<u64, Failure>)]
    pub(super) fn interface_request(&mut self, fd: i32, command: Command, at: u64) -> Result<u64, Failure> {
        match self.disk.files.stat_open(fd).map_err(failure)? {
            Shown::Socket { .. } => {}
            Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Anonymous | Shown::Ring { .. } => return Err(Errno::NotTerminal.into()),
        }
        let internet = self.disk.files.internet_endpoint(fd).is_some();
        let layout = match self.abi {
            Abi::I386 => Layout::Narrow,
            Abi::Arm64 | Abi::X64 => Layout::Wide,
        };
        let interfaces = netlink::interfaces(self.disk.files.network_source());
        match command {
            Command::Internet(_) | Command::SetInternet if !internet => return Err(Errno::NotTerminal.into()),
            Command::SetDevice | Command::SetInternet => {
                return Err(if self.identity().superuser() { Failure::Unsupported(Case::Administration) } else { Errno::NotPermitted.into() });
            }
            Command::List => {
                let mut asked = vec![0; layout.list_length()];
                if self.memory.copy_in(at, &mut asked)? < asked.len() {
                    return Err(Errno::BadAddress.into());
                }
                let interface::Room { length: room, at: buffer } = interface::room(&asked, layout);
                let (written, length) = interface::list(&interfaces, (buffer != 0).then_some(room), layout);
                if self.memory.copy_out(buffer, &written)? < written.len() {
                    return Err(Errno::BadAddress.into());
                }
                let length = u32::try_from(length).map_err(|_| state("口の並びの長さ"))?;
                if self.memory.copy_out(at, &length.to_le_bytes())? < 4 {
                    return Err(Errno::BadAddress.into());
                }
            }
            Command::Device(_) | Command::Internet(_) => {
                let mut request = vec![0; layout.length()];
                if self.memory.copy_in(at, &mut request)? < request.len() {
                    return Err(Errno::BadAddress.into());
                }
                let written = interface::answer(command, &request, &interfaces, layout)?;
                if self.memory.copy_out(at, &written)? < written.len() {
                    return Err(Errno::BadAddress.into());
                }
            }
        }
        Ok(0)
    }

    /// bind(2): `sockaddr_nl` の番号を決める。知らせの組への参加は扱わない使い方。
    ///
    /// # 契約
    /// - 拒む: 番地が合わなければ EINVAL、読めなければ EFAULT、番号が使われていれば EADDRINUSE
    /// - 後: 番号が決まって 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn route_bind(&mut self, fd: i32, at: Address, length: u32) -> Result<u64, Failure> {
        let address = self.address(at, length)?;
        let (port, groups) = netlink::parse_address(&address)?;
        if groups != 0 {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        let process = Process(self.identity().process);
        done(self.disk.files.route_bind(fd, port, process))
    }

    /// 問い合わせを送る。番号が無ければ選び、答えを積む。
    ///
    /// # 契約
    /// - 拒む: 宛先がカーネル (番号 0) でなければ ECONNREFUSED、読めなければ EFAULT、知らない問い合わせと特権のある利用者の変える頼みは扱わない使い方
    /// - 後: 送った長さ。答えが読める @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 番号を選ぶか、前の問い合わせに答えた後で断る
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Option<&[u8]>) -> Result<u64, Failure>)]
    pub(super) fn route_send(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>) -> Result<u64, Failure> {
        if let Some(address) = to {
            let (port, groups) = netlink::parse_address(address)?;
            if groups != 0 {
                return Err(Failure::Unsupported(Case::SocketOperation));
            }
            if port != 0 {
                return Err(Errno::ConnectionRefused.into());
            }
        }
        let gathered = self.gather(pieces)?;
        if !gathered.whole {
            return Err(Errno::BadAddress.into());
        }
        let process = Process(self.identity().process);
        done(self.disk.files.route_bind(fd, 0, process))?;
        let port = self.disk.files.route_name(fd).map_err(failure)?;
        let interfaces = netlink::interfaces(self.disk.files.network_source());
        let privileged = self.identity().superuser();
        for request in netlink::requests(&gathered.data) {
            let answers = match netlink::reply(&request, &interfaces, port, privileged) {
                netlink::Reply::Told(answers) => answers,
                netlink::Reply::Administration => return Err(Failure::Unsupported(Case::Administration)),
                netlink::Reply::Unknown => return Err(Failure::Unsupported(Case::SocketOperation)),
            };
            for answer in answers {
                self.disk.files.route_answer(fd, answer).map_err(failure)?;
            }
        }
        Ok(len64(gathered.data.len()))
    }

    /// 答えを一つ受けて `pieces` に写す。送り手はカーネル (番号 0)。
    ///
    /// # 契約
    /// - 拒む: 何も無くて待たないなら EAGAIN、写せなければ EFAULT
    /// - 後: 写した長さ (`MSG_TRUNC` なら伝文の長さ) と送り手の番地 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], &[Piece], Message) -> Result<Got, Failure>)]
    pub(super) fn route_receive(&mut self, fd: i32, data: &mut [u8], pieces: &[Piece], message: Message) -> Result<Got, Failure> {
        let (copied, full) = match self.disk.files.route_receive(fd, data, Reception { keep: message.peek, dontwait: message.nonblocking }) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..copied).ok_or_else(|| state("受けた長さ"))?, pieces)?;
        let length = len64(if message.whole { full } else { copied });
        Ok(Got { length, from: netlink::address(0).to_vec(), truncated: full > copied })
    }
}
