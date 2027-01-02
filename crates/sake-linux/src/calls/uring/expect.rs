//! 鎖の中の要求の失敗の判断と、全てを受ける要求の揃える長さ。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Buffer, Choice, Expect, Operation, Sending, Verdict};

use crate::calls::{Failure, Service};
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 鎖の中の要求の、失敗とみなす答え。
    pub(super) fn ring_expect(&mut self, verdict: &Verdict) -> Result<Expect, Failure> {
        let Verdict::Perform { operation, .. } = *verdict else { return Ok(Expect::Success) };
        Ok(match operation {
            Operation::Transfer { buffer: Buffer::One { length, .. } | Buffer::Fixed { length, .. } | Buffer::Pinned { length, .. } | Buffer::Selected { length, .. }, .. } => Expect::Length(length.into()),
            Operation::Transfer { buffer: Buffer::Vector { address, count }, .. } => self.ring_total(address, count)?,
            // (組から選ぶ要求の長さは、選んだときに決まる)
            Operation::Message { length, manner, choice: Choice::Group(_) | Choice::Held { .. }, .. } if manner.wait_all => Expect::Length(length.into()),
            Operation::Message { sending, descriptor, address, length, manner, .. } if manner.wait_all => match sending {
                Sending::Send { .. } | Sending::Receive => Expect::Length(length.into()),
                Sending::SendMessage | Sending::ReceiveMessage | Sending::ReceiveFramed(_) => self.ring_message_total(descriptor, address)?,
            },
            Operation::Sync { .. } => Expect::Sync,
            Operation::Stat { .. } | Operation::Names(_) => Expect::Never,
            Operation::Timeout(request) => Expect::Timeout { expiry_succeeds: request.expiry_succeeds },
            // (`Listed` は受け付けるときに `Selected` になる)
            Operation::Transfer { buffer: Buffer::Listed { .. }, .. } | Operation::Message { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::EpollControl { .. } | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } => Expect::Success,
        })
    }

    /// `msghdr` の指す `iovec` の並びの長さの合計。読めなければ、行うときに断られる。
    fn ring_message_total(&mut self, descriptor: i32, address: u64) -> Result<Expect, Failure> {
        match self.message_length(descriptor, address) {
            Ok(length) => Ok(Expect::Length(length)),
            Err(Failure::Errno(_)) => Ok(Expect::Success),
            Err(other) => Err(other),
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
            Expect::Success | Expect::Never | Expect::Sync | Expect::Timeout { .. } => 0,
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
