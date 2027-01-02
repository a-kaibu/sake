//! io_uring の、ゲストのメモリの並びと輪の扱い。
//!
//! 輪の内容はゲストと分け合うメモリにあり、[`Shared`] を通して読み書きする。要求の中身を行うのは OS の層で、ここは
//! 要求を一つずつ取り出し ([`Ring::take`])、答えを置き ([`Ring::post`])、溢れた答えを出し直す ([`Ring::flush`])。

mod completion;
mod entry;
mod layout;
mod network;
mod opcodes;
mod operation;
mod transfer;
mod chain;
mod poll;
mod waiting;
mod timeout;
mod schedule;
mod draining;
mod timers;
mod guards;
mod open;
mod naming;
mod registered;
mod slots;
mod buffers;
mod provided;
mod groups;
mod pbuf;
mod pool;
mod framed;
mod ring;
mod setup;
#[cfg(test)]
mod tests;

pub use self::open::admits_destination;
pub use self::completion::{Completion, MORE};
pub use self::entry::{Entry, Verdict, judge, probe, supported};
pub use self::layout::{Layout, Part, Region, region};
pub use self::network::{Choice, Manner, Sending};
pub use self::operation::Operation;
pub use self::naming::{NameChange, Named};
pub use self::transfer::{Buffer, Direction, Offset, TransferFlags};
pub use self::poll::{Criteria, Poll, Repeating, Repoll, Then, Woke};
pub use self::waiting::{Fired, Polls};
pub use self::timeout::{LINK_TIMEOUT, LinkRequest, TimeoutRequest, Update};
pub use self::guards::{Cancellation, Guard, Guarding, Watch};
pub use self::schedule::Schedule;
pub use self::draining::{Admission, Backlog, Barrier, Drains, Draining, Finished, Position};
pub use self::timers::{Repeat, Instants, Timebase, Timer, Timers, Timespec, nanoseconds};
pub use self::registered::{Asking, Registered, Span, admits};
pub use self::slots::{Closing, Destination, Installed, OnExec};
pub use self::chain::{Expect, Linkage, broken};
pub use self::buffers::{Registration, Vector, Wanted, admits_buffers};
pub use self::provided::{BufferLength, Change, Fate, Provision, Selecting, Use, Word, fate, listed_length};
pub use self::groups::{ELEMENT_BYTES, Groups, Mapping, Offered, buffer_flags};
pub use self::pbuf::{Asking as RingAsking, Backing, admits_ring, asked_group, asked_status};
pub use self::framed::{Framing, HEADER_BYTES, Received, Rooms};
pub use self::pool::{Mapped, Place, Pool, Wish};
pub use self::ring::{Ring, Shared, Taken};
pub use self::setup::{Asked, FEATURES, PARAMETERS, Rejected, Setup, asked, negotiate};

/// `IORING_SETUP_*`。
pub mod flags {
    /// 完了の輪の大きさを指定する。
    pub const CQ_SIZE: u32 = 1 << 3;
    /// 大きすぎる数を上限に丸める。
    pub const CLAMP: u32 = 1 << 4;
    /// 他の輪の作業の組を使う。
    pub const ATTACH_WQ: u32 = 1 << 5;
    /// 失敗した要求の後も続けて受け付ける。
    pub const SUBMIT_ALL: u32 = 1 << 7;
    /// 作業を次の呼び出しまで待たせてよい。
    pub const COOP_TASKRUN: u32 = 1 << 8;
    /// 待たせた作業があることを旗で知らせる。
    pub const TASKRUN_FLAG: u32 = 1 << 9;
    /// 要求が 128 バイト。
    pub const SQE128: u32 = 1 << 10;
    /// 答えが 32 バイト。
    pub const CQE32: u32 = 1 << 11;
    /// 要求を出すのは一つのスレッドだけ。
    pub const SINGLE_ISSUER: u32 = 1 << 12;
    /// 完了の作業を、待つ呼び出しまで遅らせる。
    pub const DEFER_TASKRUN: u32 = 1 << 13;
    /// 要求の並びの番号の列を持たない。
    pub const NO_SQARRAY: u32 = 1 << 16;
}
