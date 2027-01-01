//! 鎖の中の要求の失敗の判断と、全てを受ける要求の揃える長さ。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Buffer, Expect, Operation, Sending, Verdict};

use crate::calls::{Failure, Service};
use crate::end::state;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 鎖の中の要求の、失敗とみなす答え。
    pub(super) fn ring_expect(&mut self, verdict: &Verdict) -> Result<Expect, Failure> {
        let Verdict::Perform { operation, .. } = *verdict else { return Ok(Expect::Success) };
        Ok(match operation {
            Operation::Transfer { buffer: Buffer::One { length, .. } | Buffer::Fixed { length, .. } | Buffer::Pinned { length, .. }, .. } => Expect::Length(length.into()),
            Operation::Transfer { buffer: Buffer::Vector { address, count }, .. } => self.ring_total(address, count)?,
            Operation::Message { sending, address, length, manner, .. } if manner.wait_all => match sending {
                Sending::Send { .. } | Sending::Receive => Expect::Length(length.into()),
                Sending::SendMessage | Sending::ReceiveMessage => self.ring_message_total(address)?,
            },
            Operation::Sync { .. } => Expect::Sync,
            Operation::Timeout(request) => Expect::Timeout { expiry_succeeds: request.expiry_succeeds },
            Operation::Message { .. } | Operation::Close { .. } | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => Expect::Success,
        })
    }

    /// `msghdr` の指す `iovec` の並びの長さの合計。
    fn ring_message_total(&mut self, address: u64) -> Result<Expect, Failure> {
        // (`msg_iov` と `msg_iovlen` は、3 語目と 4 語目)
        let word = u64::try_from(self.abi.word()).map_err(|_| state("語の長さ"))?;
        let bytes = self.read_all(address.saturating_add(word.saturating_mul(2)), self.abi.word().saturating_mul(2))?;
        let words = self.abi.decode(&bytes);
        let [vectors, count] = words.as_chunks::<2>().0.first().copied().ok_or(state("読んだ長さが違う"))?;
        // (数が 32bit に収まらない並びは、行うときに断られる)
        match u32::try_from(count) {
            Ok(count) => self.ring_total(vectors, count),
            Err(_) => Ok(Expect::Success),
        }
    }

    /// 流れのソケットから全てを受ける要求が、揃える長さ。他の要求は 0。
    pub(super) fn ring_goal(&mut self, operation: Operation, fd: i32) -> Result<u64, Failure> {
        let Operation::Message { sending, manner, .. } = operation else { return Ok(0) };
        if !manner.wait_all || !sending.receives() || self.datagrams(fd) {
            return Ok(0);
        }
        let expect = self.ring_expect(&Verdict::Perform { operation, user_data: 0, quiet: false, fixed: false })?;
        Ok(match expect {
            Expect::Length(length) => length,
            Expect::Success | Expect::Sync | Expect::Timeout { .. } => 0,
        })
    }

    /// `iovec` の並びの長さの合計。並びが使えなければ、行うときに断られる。
    fn ring_total(&mut self, address: u64, count: u32) -> Result<Expect, Failure> {
        match self.ranges(address, count) {
            Ok(pieces) => Ok(Expect::Length(pieces.iter().fold(0, |sum, (_, length)| sum.saturating_add(*length)))),
            Err(Failure::Errno(_)) => Ok(Expect::Success),
            Err(other) => Err(other),
        }
    }
}
