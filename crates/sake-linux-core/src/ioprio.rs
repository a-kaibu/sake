//! I/O の順番の優先度の判断: `ioprio_get`・`ioprio_set` の値と答え。

use crate::errno::Errno;
use crate::priority::{Holder, Named, Niceness, Which};

/// 値の、種類の欄の位置 (IOPRIO_CLASS_SHIFT) と幅。
const CLASS_SHIFT: u32 = 13;
const CLASSES: u32 = 7;
/// 値の、段の欄 (下の 3 ビット)。上のビットは段の手がかりで、そのまま覚える。
const LEVELS: u32 = 7;
/// 種類: 指定なし (IOPRIO_CLASS_NONE)、実時間、順番に分ける、空いたとき。
const NONE: u32 = 0;
const REAL_TIME: u32 = 1;
const BEST_EFFORT: u32 = 2;
const IDLE: u32 = 3;

/// 一つのスレッドの I/O の優先度 (`ioprio` の 16 ビット)。初めは指定なし。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IoPriority(u16);

impl IoPriority {
    /// `ioprio_set` の引数 `value` の値。特権 (ユーザー 0) があれば `privileged`。
    ///
    /// # 契約
    /// - 拒む: 特権の無い実時間は EPERM、指定なしの段が 0 でないものと、知らない種類は EINVAL
    /// - 後: 下の 16 ビット @test(sake-linux-core ioprio::tests::values_are_judged_like_linux)
    pub const fn parsed(value: u32, privileged: bool) -> Result<IoPriority, Errno> {
        let [first, second, ..] = value.to_le_bytes();
        let taken = IoPriority(u16::from_le_bytes([first, second]));
        match (value >> CLASS_SHIFT) & CLASSES {
            NONE if value & LEVELS == 0 => Ok(taken),
            REAL_TIME if !privileged => Err(Errno::NotPermitted),
            REAL_TIME | BEST_EFFORT | IDLE => Ok(taken),
            _ => Err(Errno::Invalid),
        }
    }

    /// 値。
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// 写した子のスレッドが引き継ぐ値。指定なしは引き継がない。
    ///
    /// # 契約
    /// - 後: 種類があれば同じ値、指定なしなら初めの値 @test(sake-linux-core ioprio::tests::only_a_chosen_class_is_inherited)
    #[must_use]
    pub fn inherited(self) -> IoPriority {
        if self.class() == NONE { IoPriority::default() } else { self }
    }

    fn class(self) -> u32 {
        (u32::from(self.0) >> CLASS_SHIFT) & CLASSES
    }

    /// まとめて尋ねたときに数える値。指定なしは、nice 値から決まる順番に分ける値。
    ///
    /// # 契約
    /// - 後: 種類があれば同じ値、指定なしなら段が (nice + 20) / 5 @test(sake-linux-core ioprio::tests::an_unset_priority_follows_niceness)
    #[must_use]
    pub fn effective(self, niceness: Niceness) -> u16 {
        if self.class() != NONE {
            return self.0;
        }
        // (nice + 20 は 0 から 39 で、段は 0 から 7)
        let level = i16::from(niceness.value()).saturating_add(20).unsigned_abs() / 5;
        // (BEST_EFFORT << CLASS_SHIFT)
        level.saturating_add(0x4000)
    }
}

/// `ioprio_get`・`ioprio_set` の相手。指し方は 1 がプロセス、2 がグループ、3 が使う人。番号の 0 は呼んだプロセス `caller` のもの。
///
/// # 契約
/// - 拒む: 指し方が 1 から 3 の外なら EINVAL
/// - 後: 指す相手 @test(sake-linux-core ioprio::tests::kinds_are_counted_from_one)
pub const fn whom(named: Named, caller: &Holder) -> Result<Which, Errno> {
    // (0 は一番大きい番号になって断られる)
    Which::numbered(Named { which: named.which.wrapping_sub(1), who: named.who }, caller)
}

/// `ioprio_get` の答え。
///
/// # 契約
/// - 拒む: 指す相手が居なければ ESRCH
/// - 後: プロセスはその値そのもの、グループと使う人は数える値の一番小さい (強い) もの @test(sake-linux-core ioprio::tests::the_answer_is_the_strongest)
pub fn reported(holders: &[Holder], which: Which) -> Result<u16, Errno> {
    let mut best = None;
    for holder in holders {
        if which.covers(holder) {
            let value = match which {
                Which::Process(_) => holder.io.raw(),
                Which::Group(_) | Which::User(_) => holder.io.effective(holder.niceness),
            };
            best = Some(match best {
                Some(before) => value.min(before),
                None => value,
            });
        }
    }
    best.ok_or(Errno::NoProcess)
}

/// `ioprio_set` で、使う人 `user` が指す相手の値を変える。返すのは、変えるスレッドの番号と答え。
///
/// # 契約
/// - 後: 指す相手を順に変え、他の使う人のもの (ユーザー 0 は除く) に当たればそこで EPERM。相手が居なければ ESRCH @test(sake-linux-core ioprio::tests::others_stop_the_change)
pub fn assigned(holders: &[Holder], user: u32, which: Which) -> (Vec<u32>, Result<(), Errno>) {
    let mut changed = Vec::new();
    for holder in holders {
        if which.covers(holder) {
            if user != 0 && user != holder.user {
                return (changed, Err(Errno::NotPermitted));
            }
            changed.push(holder.process);
        }
    }
    let answer = if changed.is_empty() { Err(Errno::NoProcess) } else { Ok(()) };
    (changed, answer)
}

#[cfg(test)]
mod tests;
