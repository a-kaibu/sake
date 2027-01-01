//! 要求 (`struct io_uring_sqe`) の欄と、受け付けるときの判断。

use std::num::TryFromIntError;
use super::completion::Completion;
use crate::errno::Errno;

/// `IORING_OP_NOP`。
const NOP: u8 = 0;
/// Linux 6.8 の持つ操作の数 (`IORING_OP_LAST`)。
const OPERATIONS: u8 = 55;
/// `IOSQE_IO_DRAIN`。
const DRAIN: u8 = 1 << 1;
/// `IOSQE_IO_LINK`。
const LINK: u8 = 1 << 2;
/// `IOSQE_IO_HARDLINK`。
const HARD_LINK: u8 = 1 << 3;
/// `IOSQE_BUFFER_SELECT`。
const SELECT: u8 = 1 << 5;
/// `IOSQE_CQE_SKIP_SUCCESS`。
const SKIP: u8 = 1 << 6;
/// `IOSQE_*` の全て。
const FLAGS: u8 = 0x7F;

/// 要求の 64 バイトのうち、判断に使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 操作。
    pub opcode: u8,
    /// `IOSQE_*`。
    pub flags: u8,
    /// 優先度。
    pub priority: u16,
    /// 記述子。
    pub descriptor: i32,
    /// 位置か、第二の番地。
    pub offset: u64,
    /// 番地。
    pub address: u64,
    /// 長さ。
    pub length: u32,
    /// 操作ごとの旗。
    pub operation_flags: u32,
    /// 答えに付けて返す値。
    pub user_data: u64,
    /// 登録した身分の番号。
    pub personality: u16,
}

impl Entry {
    /// 64 バイトの並びを読む。
    ///
    /// # 契約
    /// - 後: 欄の値 @test(sake-linux-core uring::tests::entries_are_read_from_their_fields)
    #[must_use]
    pub fn read(bytes: &[u8; 64]) -> Entry {
        let part = |at: usize| bytes.get(at..).map(|rest| rest.iter().copied().chain(std::iter::repeat(0)));
        let [opcode] = take(part(0));
        let [flags] = take(part(1));
        Entry {
            opcode,
            flags,
            priority: u16::from_le_bytes(take(part(2))),
            descriptor: i32::from_le_bytes(take(part(4))),
            offset: u64::from_le_bytes(take(part(8))),
            address: u64::from_le_bytes(take(part(16))),
            length: u32::from_le_bytes(take(part(24))),
            operation_flags: u32::from_le_bytes(take(part(28))),
            user_data: u64::from_le_bytes(take(part(32))),
            personality: u16::from_le_bytes(take(part(42))),
        }
    }
}

/// `bytes` の先頭の `N` バイト。
fn take<const N: usize>(bytes: Option<impl Iterator<Item = u8>>) -> [u8; N] {
    let mut out = [0; N];
    if let Some(bytes) = bytes {
        for (place, byte) in out.iter_mut().zip(bytes) {
            *place = byte;
        }
    }
    out
}

/// 受け付けた要求の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 答えはすぐに出る。`quiet` なら成功の答えは置かない。
    Done {
        /// 答え。
        completion: Completion,
        /// 成功なら答えを置かない。
        quiet: bool,
    },
    /// 受け付けに失敗した。答えを置き、`SUBMIT_ALL` でなければ続きは受け付けない。
    Refused(Completion),
    /// Linux は受け付けるが、sake の持たない操作。値は操作の番号。
    Unheld(u8),
}

/// 要求 `entry` を、Linux の順に確かめる。
///
/// # 契約
/// - 後: 知らない操作・旗・身分は EINVAL、持たない操作は `Unheld` @test(sake-linux-core uring::tests::entries_are_judged_as_linux_does)
#[must_use]
pub fn judge(entry: &Entry) -> Verdict {
    let refused = |errno: Errno| Verdict::Refused(Completion { user_data: entry.user_data, result: errno.number().cast_signed().wrapping_neg(), flags: 0 });
    if entry.opcode >= OPERATIONS || entry.flags & !FLAGS != 0 {
        return refused(Errno::Invalid);
    }
    if !supported(entry.opcode) {
        return Verdict::Unheld(entry.opcode);
    }
    if entry.flags & SELECT != 0 {
        return refused(Errno::NotSupported);
    }
    if entry.flags & (LINK | HARD_LINK | DRAIN) != 0 {
        return Verdict::Unheld(entry.opcode);
    }
    if entry.priority != 0 || entry.personality != 0 {
        return refused(Errno::Invalid);
    }
    Verdict::Done { completion: Completion { user_data: entry.user_data, result: 0, flags: 0 }, quiet: entry.flags & SKIP != 0 }
}

/// 操作 `opcode` を行えるか。
///
/// # 契約
/// - 後: NOP だけ @test(sake-linux-core uring::tests::entries_are_judged_as_linux_does)
#[must_use]
pub const fn supported(opcode: u8) -> bool {
    matches!(opcode, NOP)
}

/// `IORING_REGISTER_PROBE` の答え。`struct io_uring_probe` の先頭 16 バイトと、続く 8 バイトずつの `wanted` 個までの操作。
///
/// # 契約
/// - 後: 持つ最後の操作の番号と、それぞれを行えるか @test(sake-linux-core uring::tests::the_probe_lists_what_can_be_done)
#[must_use]
pub fn probe(wanted: u32) -> Vec<u8> {
    let listed = match u8::try_from(wanted) {
        Ok(wanted) => wanted.min(OPERATIONS),
        Err(TryFromIntError { .. }) => OPERATIONS,
    };
    let mut bytes = vec![OPERATIONS - 1, listed];
    bytes.resize(16, 0);
    for opcode in 0..listed {
        bytes.extend_from_slice(&[opcode, 0, u8::from(supported(opcode)), 0, 0, 0, 0, 0]);
    }
    bytes
}
