//! `io_uring_setup` の引数 `struct io_uring_params` の読み書きと、大きさと旗の判断。

use sake_num::{Absent, OrAbsent as _};

use super::flags;
use super::layout::Layout;
use crate::errno::Errno;

/// `struct io_uring_params` のバイト数。
pub const PARAMETERS: usize = 120;

/// 要求の輪の要素の数の上限。
const MOST_ENTRIES: u32 = 32_768;
/// 完了の輪の要素の数の上限。
const MOST_COMPLETIONS: u32 = 2 * MOST_ENTRIES;

/// Linux 6.8 の持つ性質の全て (`IORING_FEAT_*`)。
pub const FEATURES: u32 = 0x3FFF;

/// 作り方を変えるが、sake の持たない旗: IOPOLL・SQPOLL・R_DISABLED・NO_MMAP。
const UNHELD: u32 = 1 | (1 << 1) | (1 << 6) | (1 << 14);
/// SQPOLL の無いときは誤りの旗 SQ_AFF。
const SQ_AFF: u32 = 1 << 2;
/// NO_MMAP の無いときは誤りの旗 REGISTERED_FD_ONLY。
const REGISTERED_ONLY: u32 = 1 << 15;
/// 6.8 の知る旗の全て。
const KNOWN: u32 = 0x1_FFFF;

/// 呼ぶ側が頼んだこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 要求の輪の要素の数。
    pub entries: u32,
    /// 頼んだ完了の輪の要素の数。
    pub completions: u32,
    /// `IORING_SETUP_*`。
    pub flags: u32,
    /// `ATTACH_WQ` で指す記述子。
    pub queue: u32,
    /// 予約の欄がすべて 0。
    pub clean: bool,
}

/// 決まった作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// 輪の並び。
    pub layout: Layout,
    /// `IORING_SETUP_*`。
    pub flags: u32,
}

/// 作らない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// Linux の返す誤り。
    Errno(Errno),
    /// Linux は作るが、sake の持たない作り方。
    Unheld,
}

/// `entries` と `struct io_uring_params` の内容 `bytes` から、頼んだこと。長さが足りなければ `None`。
///
/// # 契約
/// - 後: 欄の値 @test(sake-linux-core uring::tests::parameters_are_read_and_written_back)
#[must_use]
pub fn asked(entries: u32, bytes: &[u8]) -> Option<Asked> {
    // `struct io_uring_params` を 4 バイトの欄の並びとして読む。
    let (fields, _) = bytes.get(..PARAMETERS)?.as_chunks::<4>();
    let word = |at: usize| fields.get(at / 4).copied().map(u32::from_le_bytes);
    Some(Asked {
        entries,
        completions: word(4)?,
        flags: word(8)?,
        queue: word(24)?,
        clean: word(28)? == 0 && word(32)? == 0 && word(36)? == 0,
    })
}

/// 頼みを、Linux 6.8 の順に確かめて作り方を決める。
///
/// # 契約
/// - 拒む: Linux の断る数と旗は EINVAL、sake の持たない旗は `Unheld`
/// - 後: 要素の数は 2 の冪で、完了の輪は要求の輪以上 @test(sake-linux-core uring::tests::rings_are_powers_of_two_within_the_limits)
pub fn negotiate(asked: Asked) -> Result<Setup, Rejected> {
    let invalid = Rejected::Errno(Errno::Invalid);
    let Asked { entries, completions, flags: given, queue: _, clean } = asked;
    if !clean || given & !KNOWN != 0 {
        return Err(invalid);
    }
    if entries == 0 || (entries > MOST_ENTRIES && given & flags::CLAMP == 0) {
        return Err(invalid);
    }
    if given & REGISTERED_ONLY != 0 && given & (1 << 14) == 0 {
        return Err(invalid);
    }
    let requests = entries.min(MOST_ENTRIES).checked_next_power_of_two().ok_or(invalid)?;
    let finished = if given & flags::CQ_SIZE == 0 {
        requests.saturating_mul(2)
    } else {
        if completions == 0 || (completions > MOST_COMPLETIONS && given & flags::CLAMP == 0) {
            return Err(invalid);
        }
        let rounded = completions.min(MOST_COMPLETIONS).checked_next_power_of_two().ok_or(invalid)?;
        if rounded < requests {
            return Err(invalid);
        }
        rounded
    };
    let task_flag_alone = given & flags::TASKRUN_FLAG != 0 && given & (flags::COOP_TASKRUN | flags::DEFER_TASKRUN) == 0;
    let deferred_alone = given & flags::DEFER_TASKRUN != 0 && given & flags::SINGLE_ISSUER == 0;
    let affinity_alone = given & SQ_AFF != 0 && given & (1 << 1) == 0;
    if task_flag_alone || deferred_alone || affinity_alone {
        return Err(invalid);
    }
    if given & UNHELD != 0 {
        return Err(Rejected::Unheld);
    }
    let layout = Layout::new(requests, finished, given);
    Ok(Setup { layout, flags: given })
}

impl Setup {
    /// 呼ぶ側の `struct io_uring_params` の内容 `bytes` に、決まった作り方を書き込む。呼ぶ側の書いた他の欄は残る。
    ///
    /// # 契約
    /// - 後: 要素の数と性質と二つの輪の欄の場所 @test(sake-linux-core uring::tests::parameters_are_read_and_written_back)
    pub fn write_into(&self, bytes: &mut [u8; PARAMETERS]) {
        let layout = self.layout;
        let array = layout.array().absent(Absent::Omitted, 0);
        let words = [
            (0, layout.requests()),
            (4, layout.completions()),
            (20, FEATURES),
            // struct io_sqring_offsets
            (40, 0),
            (44, 4),
            (48, 16),
            (52, 24),
            (56, 36),
            (60, 32),
            (64, array),
            (68, 0),
            (72, 0),
            (76, 0),
            // struct io_cqring_offsets
            (80, 8),
            (84, 12),
            (88, 20),
            (92, 28),
            (96, 44),
            (100, 64),
            (104, 40),
            (108, 0),
            (112, 0),
            (116, 0),
        ];
        for (at, value) in words {
            if let Some(place) = bytes.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) {
                *place = value.to_le_bytes();
            }
        }
    }
}
