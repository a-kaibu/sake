//! `IOSQE_IO_DRAIN`: 指した要求は、前の要求の答えが全て置かれてから始める。待つ間に受け付けた要求は、その後ろに並ぶ。

use super::entry::Entry;

/// `IOSQE_IO_DRAIN`。
const DRAIN: u8 = 1 << 1;
/// `IOSQE_CQE_SKIP_SUCCESS`。
const SKIP: u8 = 1 << 6;
/// Linux 6.8 の持つ操作の数 (`IORING_OP_LAST`)。
const OPERATIONS: u8 = 55;
/// `IOSQE_*` の無い旗。
const UNKNOWN: u8 = 0x80;

/// 最後の答えを置いた要求の数 (2^32 で一周する)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Finished(u32);

impl Finished {
    /// まだ何も終わっていない。
    pub const NONE: Finished = Finished(0);

    /// 一つ終わった後の数。
    #[must_use]
    pub const fn another(self) -> Finished {
        Finished(self.0.wrapping_add(1))
    }
}

/// 受け付ける要求の、鎖の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    /// 鎖の先頭。
    Head,
    /// 前の要求に連なる。
    Member,
}

/// 鎖の先頭が前の要求を待つか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drains {
    /// 待たない。
    #[default]
    No,
    /// 前の要求の全ての答えを待つ。
    Yes,
}

/// 一つの要求を受け付けた判断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// 受け付ける。`Drains` は、この要求の鎖について分かったこと。
    Admitted(Drains),
    /// 成功の答えを置かない要求を出した輪では `IOSQE_IO_DRAIN` は使えない (EOPNOTSUPP)。
    Refused,
}

/// 並べた鎖が始まるための条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Barrier {
    drains: Drains,
    before: u32,
}

impl Barrier {
    /// 終わった要求が `finished` 個のとき、始められるか。並びの先頭について尋ねる。
    ///
    /// # 契約
    /// - 後: 待つ鎖は、前に受け付けた要求の数と同じだけ終わったとき @test(sake-linux-core uring::tests::draining::drained_requests_start_after_all_before_them)
    #[must_use]
    pub const fn open(self, finished: Finished) -> bool {
        matches!(self.drains, Drains::No) || self.before == finished.0
    }
}

/// 鎖の前に並ぶ鎖があるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backlog {
    /// 無い。
    Empty,
    /// 待っているものがある。
    Waiting,
}

/// 一つの輪の `IOSQE_IO_DRAIN` の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Draining {
    disabled: bool,
    active: bool,
    /// 鎖の途中で指されたので、次の鎖も待つ。
    next: bool,
    consumed: u32,
}

impl Draining {
    /// 要求の列から取り出した `entry` を受け付ける。
    ///
    /// # 契約
    /// - 後: 知らない操作と旗は何も変えない (受け付けの EINVAL)。成功の答えを置かない要求の後の `IOSQE_IO_DRAIN` は `Refused`
    ///   @test(sake-linux-core uring::tests::draining::skipped_answers_disable_draining)
    pub fn take(&mut self, entry: &Entry, position: Position) -> Admission {
        self.consumed = self.consumed.wrapping_add(1);
        if entry.opcode >= OPERATIONS || entry.flags & UNKNOWN != 0 {
            return Admission::Admitted(Drains::No);
        }
        if entry.flags & SKIP != 0 {
            self.disabled = true;
        }
        let mut drains = Drains::No;
        if entry.flags & DRAIN != 0 {
            if self.disabled {
                return Admission::Refused;
            }
            self.active = true;
            self.next = position == Position::Member;
            drains = Drains::Yes;
        }
        if self.next && position == Position::Head {
            (self.next, self.active, drains) = (false, true, Drains::Yes);
        }
        Admission::Admitted(drains)
    }

    /// 受け付け終えた長さ `length` の鎖を、すぐに始めるか並べるか。`finished` は終わった要求の数。
    ///
    /// # 契約
    /// - 後: 並べるなら始められる条件。並びが無く待つ必要も無ければ `None` @test(sake-linux-core uring::tests::draining::drained_requests_start_after_all_before_them)
    pub fn hold(&mut self, length: u32, drains: Drains, backlog: Backlog, finished: Finished) -> Option<Barrier> {
        if !self.active {
            return None;
        }
        let barrier = Barrier { drains, before: self.consumed.wrapping_sub(length) };
        if backlog == Backlog::Empty && barrier.open(finished) {
            self.active = false;
            return None;
        }
        Some(barrier)
    }
}
