//! 操作の `IORING_OP_*` の番号。

use super::network::{self, Sending};
use super::operation::{CLOSE, Operation, READ, READ_FIXED, READ_VECTOR, SYNC, WRITE, WRITE_FIXED, WRITE_VECTOR};
use super::provided::{self, Change};
use super::transfer::{Buffer, Direction};
use super::{open, poll, slots, timeout};

impl Operation {
    /// `IORING_OP_*` の番号。
    #[must_use]
    pub(super) const fn opcode(&self) -> u8 {
        match self {
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Fixed { .. } | Buffer::Pinned { .. }, .. } => READ_FIXED,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::Fixed { .. } | Buffer::Pinned { .. }, .. } => WRITE_FIXED,
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::One { .. } | Buffer::Selected { vector: false, .. }, .. } => READ,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::One { .. } | Buffer::Selected { vector: false, .. }, .. } => WRITE,
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Vector { .. } | Buffer::Selected { vector: true, .. } | Buffer::Listed { .. }, .. } => READ_VECTOR,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::Vector { .. } | Buffer::Selected { vector: true, .. } | Buffer::Listed { .. }, .. } => WRITE_VECTOR,
            Operation::Sync { .. } => SYNC,
            Operation::Close { .. } => CLOSE,
            Operation::Open { .. } => open::OPEN,
            Operation::Stat { .. } => open::STATUS,
            Operation::EpollControl { .. } => open::CONTROL,
            Operation::Names(change) => change.opcode(),
            Operation::Timeout(_) => timeout::TIMEOUT,
            Operation::TimeoutRemove { .. } => timeout::REMOVE,
            Operation::LinkTimeout(_) => timeout::LINK_TIMEOUT,
            Operation::Poll { .. } => poll::ADD,
            Operation::PollRemove { .. } => poll::REMOVE,
            Operation::Cancel(_) => poll::CANCEL,
            Operation::Message { sending: Sending::Send { .. }, .. } => network::SEND,
            Operation::Message { sending: Sending::Receive, .. } => network::RECEIVE,
            Operation::Message { sending: Sending::SendMessage, .. } => network::SEND_MESSAGE,
            Operation::Message { sending: Sending::ReceiveMessage | Sending::ReceiveFramed(_), .. } => network::RECEIVE_MESSAGE,
            Operation::Buffers(Change::Provide(_)) => provided::PROVIDE,
            Operation::Buffers(Change::Remove { .. }) => provided::REMOVE,
            Operation::Accept { .. } => network::ACCEPT,
            Operation::Connect { .. } => network::CONNECT,
            Operation::Shutdown { .. } => network::SHUTDOWN,
            Operation::Socket { .. } => network::SOCKET,
            Operation::Install { .. } => slots::INSTALL,
        }
    }
}
