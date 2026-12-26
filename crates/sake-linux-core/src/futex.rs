//! futex(2) の命令と、番地と旗の確かめ。

use crate::errno::Errno;

/// 同じプロセスの中だけで待つ旗 (FUTEX_PRIVATE_FLAG)。
const PRIVATE: u32 = 128;
/// 期限を実時間の時計で測る旗 (FUTEX_CLOCK_REALTIME)。
const REALTIME: u32 = 256;
const WAIT: u32 = 0;
const WAKE: u32 = 1;
const WAIT_BITSET: u32 = 9;
const WAKE_BITSET: u32 = 10;
const LOCK_PI2: u32 = 13;
const WAIT_REQUEUE_PI: u32 = 11;

/// `op` の頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// 待っているものを起こす。`private` なら、番地の中身を見ない。
    Wake {
        /// 同じプロセスの中の待ち手だけを起こすか。
        private: bool,
    },
    /// 番地の値が同じ間だけ待つ。
    Wait,
    /// 待ちの列の付け替えと、優先度を渡す鍵。
    Other,
}

/// futex(2) の命令 `op` と、WAIT_BITSET・WAKE_BITSET の見る印 `bitset` の確かめ。
///
/// # 契約
/// - 拒む: 無い命令と、実時間の時計を測れない命令の旗は ENOSYS、印の 0 は EINVAL
/// - 後: 命令の表の通り @test(sake-linux-core futex::tests::operations_follow_the_table)
///
/// 篩型で絞らない: どの値でも
pub const fn operation(op: u32, bitset: u32) -> Result<Operation, Errno> {
    let private = op & PRIVATE != 0;
    let command = op & !(PRIVATE | REALTIME);
    if op & REALTIME != 0 && !matches!(command, WAIT | WAIT_BITSET | WAIT_REQUEUE_PI | LOCK_PI2) {
        return Err(Errno::NoCall);
    }
    match command {
        WAKE_BITSET | WAIT_BITSET if bitset == 0 => Err(Errno::Invalid),
        WAKE | WAKE_BITSET => Ok(Operation::Wake { private }),
        WAIT | WAIT_BITSET => Ok(Operation::Wait),
        0..=LOCK_PI2 => Ok(Operation::Other),
        _ => Err(Errno::NoCall),
    }
}

#[cfg(test)]
mod tests;
