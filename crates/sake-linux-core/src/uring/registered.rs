//! 登録した記述子の表 (`IORING_REGISTER_FILES`)。枠ごとに、輪が持つ開いたものの番号。

use super::operation::Operation;
use super::slots::{Destination, Installed};
use crate::errno::Errno;

/// 表の枠の最も多い数 (`IORING_MAX_FIXED_FILES`)。
const MOST_FILES: u32 = 1 << 20;

/// 登録を頼む大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asking {
    /// 枠の数。
    pub count: u32,
    /// 呼んだプロセスの記述子の番号の上限。
    pub limit: u32,
}

/// 置き換える範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 始めの枠。
    pub offset: u32,
    /// 枠の数。
    pub count: u32,
}

/// 頼んだ大きさの表を作れるか。
///
/// # 契約
/// - 拒む: 枠が無ければ EINVAL、`IORING_MAX_FIXED_FILES` か記述子の上限より多ければ EMFILE
/// - 後: 作れる大きさ @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
///
/// # Errors
///
/// 上の条件。
pub const fn admits(asked: Asking) -> Result<(), Errno> {
    if asked.count == 0 {
        return Err(Errno::Invalid);
    }
    if asked.count > MOST_FILES || asked.count > asked.limit {
        return Err(Errno::TooManyOpen);
    }
    Ok(())
}

/// 登録した記述子の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    slots: Vec<Option<u64>>,
    /// 空きを探し始める枠。置いた枠の次か、空けた枠。
    hint: usize,
    /// 空きを選ぶ範囲 (`IORING_REGISTER_FILE_ALLOC_RANGE`)。
    start: usize,
    end: usize,
}

impl Registered {
    /// 枠ごとに持つものを `slots` にした表。
    #[must_use]
    pub const fn new(slots: Vec<Option<u64>>) -> Registered {
        let end = slots.len();
        Registered { slots, hint: 0, start: 0, end }
    }

    /// 枠 `index` の持つもの。枠の外か空なら `None`。
    ///
    /// # 契約
    /// - 後: 置いたもの @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    #[must_use]
    pub fn get(&self, index: i32) -> Option<u64> {
        let at = usize::try_from(index).ok()?;
        self.slots.get(at).copied().flatten()
    }

    /// 範囲 `asked` を置き換えられるか。
    ///
    /// # 契約
    /// - 拒む: 終わりが 32 ビットを超えれば EOVERFLOW、表の外なら EINVAL
    /// - 後: 範囲の全ての枠がある @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn check(&self, asked: Span) -> Result<(), Errno> {
        let end = asked.offset.checked_add(asked.count).ok_or(Errno::Overflow)?;
        match usize::try_from(end) {
            Ok(end) if end <= self.slots.len() => Ok(()),
            Ok(_) | Err(_) => Err(Errno::Invalid),
        }
    }

    /// 枠 `slot` の持つものを `value` にして、前に持っていたものを返す。枠が無ければ `value` を返す。
    ///
    /// # 契約
    /// - 後: 持つものは一つずつ表か答えにある @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    pub fn replace(&mut self, slot: u32, value: Option<u64>) -> Option<u64> {
        let Ok(at) = usize::try_from(slot) else { return value };
        let Some(held) = self.slots.get_mut(at) else { return value };
        let previous = std::mem::replace(held, value);
        if previous.is_some() {
            self.hint = at;
        }
        if value.is_some() {
            self.hint = at.saturating_add(1);
        }
        previous
    }

    /// 開いた `value` を `into` の枠に置く。
    ///
    /// # 契約
    /// - 拒む: 空きを選べなければ ENFILE、表の外の枠なら EINVAL。拒めば枠は変えない
    /// - 後: Linux と同じ順で選んだ枠 @test(sake-linux-core uring::tests::registering::free_slots_are_chosen_from_the_hint)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn install(&mut self, into: Destination, value: u64) -> Result<Installed, Errno> {
        let (at, answer) = match into {
            Destination::Slot(slot) => (slot, 0),
            Destination::Free => {
                let free = u32::try_from(self.free()?).map_err(|_| Errno::TooManyInSystem)?;
                (free, free)
            }
        };
        if !self.holds_slot(at) {
            return Err(Errno::Invalid);
        }
        Ok(Installed { answer, previous: self.replace(at, Some(value)) })
    }

    /// 枠 `slot` を空けて、持っていたものを返す (`close` の枠の指定)。
    ///
    /// # 契約
    /// - 拒む: 表の外なら EINVAL、空なら EBADF
    /// - 後: 枠は空 @test(sake-linux-core uring::tests::registering::free_slots_are_chosen_from_the_hint)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn remove(&mut self, slot: u32) -> Result<u64, Errno> {
        if !self.holds_slot(slot) {
            return Err(Errno::Invalid);
        }
        self.replace(slot, None).ok_or(Errno::BadDescriptor)
    }

    /// 空きを選ぶ範囲を `asked` にする。
    ///
    /// # 契約
    /// - 拒む: [`Registered::check`] と同じ
    /// - 後: 範囲の始めから探す @test(sake-linux-core uring::tests::registering::free_slots_are_chosen_from_the_hint)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn restrict(&mut self, asked: Span) -> Result<(), Errno> {
        self.check(asked)?;
        let (Ok(start), Ok(count)) = (usize::try_from(asked.offset), usize::try_from(asked.count)) else { return Err(Errno::Invalid) };
        (self.start, self.end, self.hint) = (start, start.saturating_add(count), start);
        Ok(())
    }

    /// 表に枠 `slot` があるか。
    fn holds_slot(&self, slot: u32) -> bool {
        match usize::try_from(slot) {
            Ok(at) => at < self.slots.len(),
            Err(_) => false,
        }
    }

    /// 空いた枠。探し始める枠から範囲の終わりまで、無ければ範囲の始めから元の所まで (`io_file_bitmap_get`)。
    fn free(&mut self) -> Result<usize, Errno> {
        let empty = |from: usize, to: usize| (from..to.min(self.slots.len())).find(|&at| matches!(self.slots.get(at), Some(None)));
        if let Some(at) = empty(self.hint, self.end) {
            return Ok(at);
        }
        if self.hint == self.start {
            return Err(Errno::TooManyInSystem);
        }
        let found = empty(self.start, self.hint);
        self.hint = self.start;
        found.ok_or(Errno::TooManyInSystem)
    }

    /// 持っているものの全て。
    ///
    /// # 契約
    /// - 後: 空でない枠の中身 @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    #[must_use]
    pub fn held(&self) -> Vec<u64> {
        let mut held = Vec::new();
        for slot in self.slots.iter().flatten() {
            held.push(*slot);
        }
        held
    }
}

impl Operation {
    /// 一度行っても終わらず、答えを置いて続ける要求か (`IORING_ACCEPT_MULTISHOT` と `IORING_RECV_MULTISHOT`)。
    #[must_use]
    pub const fn repeating(&self) -> bool {
        match self {
            Operation::Accept { repeating, .. } => *repeating,
            Operation::Message { manner, .. } => manner.repeating,
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } => false,
        }
    }

    /// 繰り返す要求が、答え `result` の後も続けるか。受け付けは成功の間、受け取りは受け取れた間。
    ///
    /// # 契約
    /// - 後: 繰り返す要求だけが続ける @test(sake-linux-core uring::tests::providing::repeating_requests_go_on_while_they_move)
    #[must_use]
    pub const fn goes_on(&self, result: i32) -> bool {
        match self {
            Operation::Accept { repeating, .. } => *repeating && result >= 0,
            Operation::Message { manner, .. } => manner.repeating && result > 0,
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } => false,
        }
    }

    /// 開くものを記述子でなく置く枠。
    #[must_use]
    pub const fn destination(&self) -> Option<Destination> {
        match self {
            Operation::Accept { into, .. } | Operation::Open { into, .. } | Operation::Socket { into, .. } => *into,
            Operation::Transfer { .. } | Operation::Message { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Install { .. } => None,
        }
    }

    /// 指す記述子。記述子の指すものに対して行わない操作は `None`。
    ///
    /// # 契約
    /// - 後: 置き換えた番号 @test(sake-linux-core uring::tests::registering::an_operation_can_be_pointed_elsewhere)
    #[must_use]
    pub const fn descriptor(&self) -> Option<i32> {
        match self {
            Operation::Transfer { descriptor, .. } | Operation::Sync { descriptor, .. } | Operation::Poll { descriptor, .. } | Operation::Message { descriptor, .. } | Operation::Accept { descriptor, .. } | Operation::Connect { descriptor, .. } | Operation::Shutdown { descriptor, .. } | Operation::Install { descriptor, .. } => Some(*descriptor),
            Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Socket { .. } => None,
        }
    }

    /// 記述子の指すものに対して行う操作の、記述子を `fd` にしたもの。他の操作は変わらない。
    ///
    /// # 契約
    /// - 後: 指す記述子は `fd` @test(sake-linux-core uring::tests::registering::an_operation_can_be_pointed_elsewhere)
    #[must_use]
    pub const fn redirected(self, fd: i32) -> Operation {
        // (欄を束ねる `|` の腕は Flux の検査器が落ちるので、操作ごとに組み直す)
        match self {
            Operation::Transfer { direction, descriptor: _, offset, buffer, flags } => Operation::Transfer { direction, descriptor: fd, offset, buffer, flags },
            Operation::Sync { descriptor: _, ranged } => Operation::Sync { descriptor: fd, ranged },
            Operation::Poll { descriptor: _, events, repeating } => Operation::Poll { descriptor: fd, events, repeating },
            Operation::Message { sending, descriptor: _, address, length, flags, manner, choice } => Operation::Message { sending, descriptor: fd, address, length, flags, manner, choice },
            Operation::Accept { descriptor: _, at, size, flags, repeating, into } => Operation::Accept { descriptor: fd, at, size, flags, repeating, into },
            Operation::Connect { descriptor: _, at, length } => Operation::Connect { descriptor: fd, at, length },
            Operation::Shutdown { descriptor: _, how } => Operation::Shutdown { descriptor: fd, how },
            Operation::Install { descriptor: _, on_exec } => Operation::Install { descriptor: fd, on_exec },
            Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Socket { .. } => self,
        }
    }
}
