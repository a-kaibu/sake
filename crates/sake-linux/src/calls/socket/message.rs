//! msghdr を使う送り受けと、受けた内容の書き戻し。

use super::*;
use sake_mem::guest::len64;
use crate::end::state;
use sake_files::{Family, Refusal, SocketKind};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Message};
use crate::calls::files::failure;
use sake_cpu::alu::low32;
use super::{Header, total, datagram_message, local_address, internet_message, room, HEADER_FIELDS, CONTROL_LENGTH_FIELD, FLAGS_FIELD, TRUNCATED, MOST_PIECES, STORAGE_LENGTH, DONT_WAIT};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 流れのソケットの送り受けの旗を読む。伝文のソケットと扱わない旗は扱わない使い方。
    pub(super) fn stream_message(&self, fd: i32, flags: u32) -> Result<Message, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        match (kind, socket::message(flags)) {
            (SocketKind::Stream, Some(message)) if !message.whole => Ok(message),
            (SocketKind::Stream | SocketKind::Datagram | SocketKind::Packet, _) => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }

    /// recvfrom(2): 送り手の名前は、`from` があれば `size` の長さの所に書く。`recv` は番地の無い `recvfrom`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、扱わない旗や繋がっていない伝文は扱わない使い方、
    ///   つながっていなければ EINVAL、何も無くて待たないなら EAGAIN、写せなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, u32, Piece) -> Result<u64, Failure>)]
    pub(in crate::calls) fn receive_from(&mut self, fd: i32, (start, length): Piece, flags: u32, (from, size): Piece) -> Result<u64, Failure> {
        if self.internet_stream(fd) {
            let message = internet_message(flags)?;
            let got = self.receive_internet(fd, &[(start, length)], message)?;
            // (TCP は送り手の番地を答えない)
            if from != 0 {
                self.write_length(size, 0)?;
            }
            return Ok(got);
        }
        if self.disk.files.socket_kind(fd).map_err(failure)? == SocketKind::Datagram {
            let message = datagram_message(flags)?;
            let got = self.receive_datagram(fd, &[(start, length)], message)?;
            if from != 0 {
                if got.from.is_empty() {
                    self.write_length(size, 0)?;
                } else {
                    self.write_address(&got.from, from, size)?;
                }
            }
            return Ok(got.length);
        }
        let message = self.stream_message(fd, flags)?;
        let got = self.receive_stream(fd, &[(start, length)], message)?;
        if from != 0 {
            let name = self.disk.files.peer_name(fd).map_err(failure)?;
            // (送り手に名前が無いか、何も受けなければ、長さは 0)
            if name.is_empty() || got == 0 {
                self.write_length(size, 0)?;
            } else {
                self.write_local(&name, from, size)?;
            }
        }
        Ok(got)
    }

    /// 流れのソケットから `pieces` へ受ける。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ EINVAL、何も無くて待たないなら EAGAIN、写せなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<u64, Failure>)]
    pub(super) fn receive_stream(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        if self.disk.files.socket_piece(fd).is_none() {
            return Err(Errno::Invalid.into());
        }
        let asked = total(pieces);
        if asked == 0 {
            // (何も受けない呼び出しも、内容が無ければ待つ)
            return match self.disk.files.look(fd, &mut [0]) {
                Ok(_) => Ok(0),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
                Err(other) => Err(failure(other)),
            };
        }
        if !message.peek {
            return self.read_pipe(fd, pieces, message.nonblocking);
        }
        let mut data = room(asked)?;
        let count = match self.disk.files.peek(fd, &mut data) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..count).ok_or_else(|| state("見た長さ"))?, pieces)?;
        Ok(len64(count))
    }

    /// `data` を `pieces` の順に写す。
    ///
    /// # 契約
    /// - 拒む: 写せなければ EFAULT
    /// - 後: 写した @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, &[u8], &[Piece]) -> Result<(), Failure>)]
    pub(in crate::calls) fn scatter(&mut self, data: &[u8], pieces: &[Piece]) -> Result<(), Failure> {
        let mut rest = data;
        for &(start, length) in pieces {
            let count = usize::try_from(length.min(len64(rest.len()))).map_err(|_| state("写す長さ"))?;
            let (piece, after) = rest.split_at_checked(count).ok_or_else(|| state("写す長さ"))?;
            if self.memory.copy_out(start, piece)? < piece.len() {
                return Err(Errno::BadAddress.into());
            }
            rest = after;
        }
        Ok(())
    }

    /// `msghdr` を読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、名前の長さが負なら EINVAL、並びが 1024 を超えれば EMSGSIZE、
    /// - 後: 欄の値 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address) -> Result<Header, Failure>)]
    pub(super) fn header(&mut self, fd: i32, at: Address) -> Result<Header, Failure> {
        let mut bytes = vec![0; self.abi.word().saturating_mul(HEADER_FIELDS)];
        if self.memory.copy_in(at, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let words = self.abi.decode(&bytes);
        let &[name, name_length, table, count, control, control_length, _] = words.as_slice() else { return Err(state("msghdr の欄").into()) };
        let name_length = if name == 0 { 0 } else { low32(name_length).cast_signed() };
        let Ok(name_length) = u32::try_from(name_length) else { return Err(Errno::Invalid.into()) };
        if count > MOST_PIECES {
            return Err(Errno::MessageTooLong.into());
        }
        let descriptor = u32::try_from(fd).map_err(|_| state("記述子"))?;
        let pieces = self.pieces(descriptor, table, count)?;
        Ok(Header { name, name_length, pieces, control, control_length })
    }

    /// `header` の補助の内容を確かめる。相手に見える違いの無いものだけを受け付ける。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、長すぎれば ENOBUFS、合わなければ EINVAL、自分のものでない資格なら EPERM、
    ///   AF_UNIX の外の補助の内容と、記述子を渡すのと、特権で他の資格を名乗るのは扱わない使い方
    /// - 後: 確かめた @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, &Header) -> Result<(), Failure>)]
    fn check_ancillary(&mut self, fd: i32, header: &Header) -> Result<(), Failure> {
        if self.disk.files.socket_facts(fd).map_err(failure)?.family != Family::Local {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        let mut bytes = vec![0; socket::control_length(header.control_length)?];
        if self.memory.copy_in(header.control, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let identity = self.identity();
        let view = self.view();
        let sender = socket::Sender { process: identity.process, user: view.users.seen(identity.user), group: view.groups.seen(identity.group), privileged: identity.user.number() == 0 };
        match socket::ancillary(&bytes, self.abi.word(), sender)? {
            socket::Ancillary::Nothing => Ok(()),
            socket::Ancillary::Descriptors | socket::Ancillary::Impersonation => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }

    /// sendmsg(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、[`Service::header`] と補助の内容と送りの理由
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_message(&mut self, fd: i32, at: Address, flags: u32) -> Result<u64, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        let header = self.header(fd, at)?;
        if header.control_length != 0 {
            self.check_ancillary(fd, &header)?;
        }
        let address = if header.name_length == 0 { None } else { Some(self.address(header.name, header.name_length.min(STORAGE_LENGTH))?) };
        if self.internet_stream(fd) {
            let message = internet_message(flags)?;
            return self.send_internet(fd, &header.pieces, message);
        }
        match kind {
            SocketKind::Datagram => {
                let message = datagram_message(flags)?;
                self.send_datagram(fd, &header.pieces, address.as_deref(), message.nonblocking)
            }
            SocketKind::Stream | SocketKind::Packet => {
                let message = self.stream_message(fd, flags)?;
                self.send_stream(fd, &header.pieces, address.is_some(), message)
            }
        }
    }

    /// sendmmsg(2): `msghdr` と送った長さの欄の並びを順に送り、送れた数を答える。
    ///
    /// # 契約
    /// - 拒む: 一つ目を送れなければ、その理由 ([`Service::send_message`])
    /// - 後: 送れた分の長さの欄を書く。二つ目からは待たない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 一つ目の失敗と同じ
    #[flux_rs::spec(fn(&mut Self, i32, Address, (u32, u32)) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_messages(&mut self, fd: i32, at: Address, (count, flags): (u32, u32)) -> Result<u64, Failure> {
        self.disk.files.socket_kind(fd).map_err(failure)?;
        let word = len64(self.abi.word());
        // (`msghdr` の 7 欄の後に 4 バイトの長さがあり、次の組は欄の境に始まる)
        let stride = word.saturating_mul(len64(HEADER_FIELDS).saturating_add(1));
        let mut sent = 0u64;
        while sent < u64::from(count).min(MOST_PIECES) {
            let entry = at.wrapping_add(stride.saturating_mul(sent));
            let asked = if sent == 0 { flags } else { flags | DONT_WAIT };
            let length = match self.send_message(fd, entry, asked) {
                Ok(length) => low32(length),
                Err(Failure::Errno(_)) if sent > 0 => break,
                Err(failure) => return Err(failure),
            };
            let length = length.to_le_bytes();
            if self.memory.copy_out(entry.wrapping_add(word.saturating_mul(len64(HEADER_FIELDS))), &length)? < length.len() {
                return Err(Errno::BadAddress.into());
            }
            sent = sent.saturating_add(1);
        }
        Ok(sent)
    }

    /// recvmsg(2): 送り手の名前、補助の内容の長さ (何も添えないので 0)、旗を `msghdr` に書く。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、[`Service::header`] と受けの理由、書けなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn receive_message(&mut self, fd: i32, at: Address, flags: u32) -> Result<u64, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        let header = self.header(fd, at)?;
        let internet = self.internet_stream(fd);
        let socket::Receiving { flags, returned } = socket::receiving(flags);
        let (got, from, truncated) = match kind {
            // (TCP は送り手の番地を答えない)
            SocketKind::Stream if internet => (self.receive_internet(fd, &header.pieces, internet_message(flags)?)?, Vec::new(), false),
            SocketKind::Datagram => {
                let message = datagram_message(flags)?;
                let got = self.receive_datagram(fd, &header.pieces, message)?;
                (got.length, got.from, got.truncated)
            }
            SocketKind::Stream | SocketKind::Packet => {
                let message = self.stream_message(fd, flags)?;
                let got = self.receive_stream(fd, &header.pieces, message)?;
                let name = if header.name == 0 || got == 0 { Vec::new() } else { self.disk.files.peer_name(fd).map_err(failure)? };
                let from = if name.is_empty() { name } else { local_address(&name)? };
                (got, from, false)
            }
        };
        let word = len64(self.abi.word());
        if header.name != 0 {
            let size = at.wrapping_add(word);
            if from.is_empty() {
                self.write_length(size, 0)?;
            } else {
                self.write_address(&from, header.name, size)?;
            }
        }
        let empty = vec![0; self.abi.word()];
        let told = if truncated { TRUNCATED } else { 0 } | returned;
        for (field, bytes) in [(CONTROL_LENGTH_FIELD, empty.as_slice()), (FLAGS_FIELD, told.to_le_bytes().as_slice())] {
            if self.memory.copy_out(at.wrapping_add(word.saturating_mul(field)), bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(got)
    }

    /// 番地の長さの欄を読んで確かめ、`length` を書く。
    pub(super) fn write_length(&mut self, size: Address, length: u32) -> Result<(), Failure> {
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        if i32::from_le_bytes(room) < 0 {
            return Err(Errno::Invalid.into());
        }
        if self.memory.copy_out(size, &length.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(()) }
    }
}
