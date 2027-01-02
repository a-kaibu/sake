//! バッファの組から選ぶ読みと受け取り、組へ足す・取り除く要求。バッファは行ってみるときに選び、待つことになれば組へ戻す。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{BufferLength, Change, Choice, Fate, Framing, Operation, Selecting, Sending, Use, Word, fate, listed_length};

use super::perform::{Performed, negative};
use super::running::{Attempt, finished};
use crate::calls::{Failure, Listed, Service};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;

/// 行ってみる要求の、記述子と、前に移し終えた長さと、先へ進む鎖。
#[derive(Clone, Copy, Debug)]
pub(super) struct Trying {
    pub(super) fd: i32,
    pub(super) resumed: Option<u32>,
    pub(super) chain: Option<u64>,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `PROVIDE_BUFFERS` と `REMOVE_BUFFERS`。
    ///
    /// # 契約
    /// - 拒む: 渡されたことの無い組から取り除くのは ENOENT
    /// - 後: 足して 0、または取り除いた数 @test(uring::rings_choose_provided_buffers_like_linux)
    pub(super) fn ring_buffers(&mut self, number: u64, change: Change) -> Result<Performed, Failure> {
        let groups = &mut self.rings.get_mut(number).ok_or(state("輪が無い"))?.groups;
        let result = match change {
            Change::Provide(provision) => {
                match groups.provide(provision) {
                    Ok(()) => 0,
                    Err(refused) => negative(refused),
                }
            }
            Change::Remove { group, count } => match groups.remove(group, usize::try_from(count).map_err(|_| state("取り除く数"))?) {
                Ok(removed) => i32::try_from(removed).map_err(|_| state("取り除いた数"))?,
                Err(refused) => negative(refused),
            },
        };
        Ok(Performed::answered(result))
    }

    /// 輪 `number` の要求の `operation` を行ってみる。待つことになれば、次に行う形も返す。
    ///
    /// # 契約
    /// - 拒む: 持たない使い方は扱わない使い方。組が空なら ENOBUFS の答え。メモリやホストの障害はそのまま
    /// - 後: 選んだバッファは、使って旗で知らせるか、組へ戻すか、要求が持つ @test(uring::rings_choose_provided_buffers_like_linux)
    pub(super) fn ring_try(&mut self, number: u64, operation: Operation, trying: Trying) -> Result<(Attempt, Operation), Failure> {
        let Some(selecting) = operation.selecting() else {
            let mut attempt = self.ring_tried(number, operation, trying.fd, trying.resumed)?;
            if let Attempt::Done { flags, .. } = &mut attempt {
                *flags |= operation.held_flags();
            }
            return Ok((attempt, operation));
        };
        if let Some(refused) = self.ring_unselectable(selecting, trying.fd)? {
            return Ok((finished(negative(refused)), operation));
        }
        let Some(buffer) = self.ring_offered(number, selecting.group)? else { return Ok((finished(negative(Errno::NoBuffers)), operation)) };
        let length = buffer.fitted(selecting.wanted);
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        instance.resize(trying.chain, length);
        let chosen = operation.with_buffer(buffer);
        let mut attempt = self.ring_tried(number, chosen, trying.fd, trying.resumed)?;
        let outcome = match attempt {
            Attempt::Done { result, .. } => Ok(result),
            Attempt::Blocked(done) => Err(done),
        };
        let fate = fate(selecting.used, outcome);
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.groups.settle(selecting.group, buffer, fate);
        let next = match fate {
            Fate::Used => {
                if let Attempt::Done { flags, .. } = &mut attempt {
                    *flags |= buffer.flags();
                }
                chosen
            }
            Fate::Returned => operation.narrowed(BufferLength(length)),
            Fate::Kept => chosen,
        };
        Ok((attempt, next))
    }

    /// 組から選ぶ recvmsg は、受け付けで `msghdr` の並び (一つまで) の長さを読んで、要求の長さにする。他の要求は変わらない。
    pub(super) fn ring_listed(&mut self, operation: Operation, fd: i32) -> Result<Result<Operation, Errno>, Failure> {
        let Operation::Message { sending: Sending::ReceiveMessage, choice: Choice::Group(_), address, .. } = operation else { return Ok(Ok(operation)) };
        // (開いていないものとソケットでないものは、行うときに断る)
        if self.disk.files.socket_kind(fd).is_err() {
            return Ok(Ok(operation));
        }
        match self.message_listed(address) {
            Ok(Listed { length, rooms }) => {
                let listed = listed_length(length, self.ring_word()).map(|length| operation.narrowed(BufferLength(length)));
                Ok(listed.and_then(|listed| if listed.repeating() { Ok(listed.framed(Framing::new(rooms)?)) } else { Ok(listed) }))
            }
            Err(Failure::Errno(refused)) => Ok(Err(refused)),
            Err(other) => Err(other),
        }
    }

    /// ゲストの欄の幅。
    pub(super) const fn ring_word(&self) -> Word {
        if self.abi.word() == 4 { Word::Narrow } else { Word::Wide }
    }

    /// バッファを選ぶ前に断る誤り。開いていない記述子と、ソケットでないものの recv。
    fn ring_unselectable(&self, selecting: Selecting, fd: i32) -> Result<Option<Errno>, Failure> {
        if self.disk.files.description_number(fd).is_err() {
            return Ok(Some(Errno::BadDescriptor));
        }
        if selecting.used == Use::Read || self.internet_stream(fd) {
            return Ok(None);
        }
        match self.disk.files.socket_kind(fd).map_err(crate::calls::files::failure) {
            Ok(_) => Ok(None),
            Err(Failure::Errno(refused)) => Ok(Some(refused)),
            Err(other) => Err(other),
        }
    }
}
