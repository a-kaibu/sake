//! 登録した記述子の表 (`IORING_REGISTER_FILES`)。枠ごとに、輪が持つ開いたものの番号。

use super::operation::Operation;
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
pub struct Registered(Vec<Option<u64>>);

impl Registered {
    /// 枠ごとに持つものを `slots` にした表。
    #[must_use]
    pub const fn new(slots: Vec<Option<u64>>) -> Registered {
        Registered(slots)
    }

    /// 枠 `index` の持つもの。枠の外か空なら `None`。
    ///
    /// # 契約
    /// - 後: 置いたもの @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    #[must_use]
    pub fn get(&self, index: i32) -> Option<u64> {
        let at = usize::try_from(index).ok()?;
        self.0.get(at).copied().flatten()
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
            Ok(end) if end <= self.0.len() => Ok(()),
            Ok(_) | Err(_) => Err(Errno::Invalid),
        }
    }

    /// 枠 `slot` の持つものを `value` にして、前に持っていたものを返す。枠が無ければ `value` を返す。
    ///
    /// # 契約
    /// - 後: 持つものは一つずつ表か答えにある @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    pub fn replace(&mut self, slot: u32, value: Option<u64>) -> Option<u64> {
        match usize::try_from(slot).ok().and_then(|at| self.0.get_mut(at)) {
            Some(held) => std::mem::replace(held, value),
            None => value,
        }
    }

    /// 持っているものの全て。
    ///
    /// # 契約
    /// - 後: 空でない枠の中身 @test(sake-linux-core uring::tests::registering::the_table_keeps_what_it_is_given)
    #[must_use]
    pub fn held(&self) -> Vec<u64> {
        let mut held = Vec::new();
        for slot in self.0.iter().flatten() {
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
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Connect { .. } | Operation::Shutdown { .. } => false,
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
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Connect { .. } | Operation::Shutdown { .. } => false,
        }
    }

    /// 指す記述子。記述子の指すものに対して行わない操作は `None`。
    ///
    /// # 契約
    /// - 後: 置き換えた番号 @test(sake-linux-core uring::tests::registering::an_operation_can_be_pointed_elsewhere)
    #[must_use]
    pub const fn descriptor(&self) -> Option<i32> {
        match self {
            Operation::Transfer { descriptor, .. } | Operation::Sync { descriptor, .. } | Operation::Poll { descriptor, .. } | Operation::Message { descriptor, .. } | Operation::Accept { descriptor, .. } | Operation::Connect { descriptor, .. } | Operation::Shutdown { descriptor, .. } => Some(*descriptor),
            Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => None,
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
            Operation::Accept { descriptor: _, at, size, flags, repeating } => Operation::Accept { descriptor: fd, at, size, flags, repeating },
            Operation::Connect { descriptor: _, at, length } => Operation::Connect { descriptor: fd, at, length },
            Operation::Shutdown { descriptor: _, how } => Operation::Shutdown { descriptor: fd, how },
            Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => self,
        }
    }
}
