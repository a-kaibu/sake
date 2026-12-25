//! `open` と `fcntl` の旗の読み書き。ファイルの層を呼ばない計算。

use sake_cpu::alu::low32;
use sake_files::{Access, Create, LastLink, Open, Opened, Status};

/// 開き方の旗と、記述子に残る状態。
const STATUS: [(u32, Status); 5] = [(4, Status::NONBLOCK), (8, Status::APPEND), (0x40, Status::ASYNC), (0x80, Status::SYNC), (0x40_0000, Status::DATA_SYNC)];
const NOFOLLOW: u32 = 0x100;
const CREATE: u32 = 0x200;
const TRUNCATE: u32 = 0x400;
const EXCLUSIVE: u32 = 0x800;
const DIRECTORY: u32 = 0x10_0000;
const SYMLINK: u32 = 0x20_0000;
const CLOSE_ON_EXEC: u32 = 0x100_0000;
/// 意味を確かめた旗の全て。
const OPEN: [u32; 13] = [3, 4, 8, 0x40, 0x80, 0x40_0000, NOFOLLOW, CREATE, TRUNCATE, EXCLUSIVE, DIRECTORY, SYMLINK, CLOSE_ON_EXEC];
/// 書いたことのある記述子に、カーネルが付ける旗 (FWASWRITTEN)。
const WRITTEN: u32 = 0x1_0000;

/// `open` の旗を拒む理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// 向きが 3 (EINVAL)。
    Direction,
    /// 意味を確かめていない旗がある。
    Unmeasured,
}

/// 旗の中の、記述子に残る状態。
///
/// # 契約
/// - 後: `flags` に立っている状態の全て @test(sake-mac flags::tests::flags_read_back_as_built)
///
/// 篩型で絞らない: 旗はどの値でも (知らないビットは読まない)
pub(crate) fn status(flags: u32) -> Status {
    Status::from_bits(flags, &STATUS)
}

/// `open` の旗と権限から、開き方。
///
/// # 契約
/// - 拒む: 向きが 3 なら `Direction`、そうでなく意味を確かめていない旗があれば `Unmeasured` @test(sake-mac flags::tests::unknown_flags_are_refused)
/// - 後: 開き方 @test(every_call_answers_as_macos_did)
///
/// 篩型で絞らない: 旗と権限はどの値でも (知らなければ拒む)
pub(crate) fn opening(flags: u32, mode: u16) -> Result<Open, Refused> {
    let access = match flags & 3 {
        0 => Access::Read,
        1 => Access::Write,
        2 => Access::ReadWrite,
        _ => return Err(Refused::Direction),
    };
    if OPEN.iter().fold(flags, |rest, known| rest & !known) != 0 {
        return Err(Refused::Unmeasured);
    }
    let has = |bit: u32| flags & bit != 0;
    let create = match (has(CREATE), has(EXCLUSIVE)) {
        (false, _) => Create::No,
        (true, false) => Create::Missing(mode),
        (true, true) => Create::New(mode),
    };
    let link = if has(NOFOLLOW) {
        LastLink::Refuse
    } else if has(SYMLINK) {
        LastLink::Open
    } else {
        LastLink::Follow
    };
    Ok(Open { access, status: status(flags), create, link, truncate: has(TRUNCATE), directory: has(DIRECTORY), largest: None, close_on_exec: has(CLOSE_ON_EXEC), kept: 0 })
}

/// `F_GETFL` の答える旗。
///
/// # 契約
/// - 後: 向き・状態・書いたことの旗 @test(sake-mac flags::tests::open_flags_show_what_they_set)
///
/// 篩型で絞らない: どの記述子でも
pub(crate) fn shown(opened: Opened) -> u32 {
    let mut flags = match opened.access {
        Access::Read => 0,
        Access::Write => 1,
        Access::ReadWrite => 2,
    };
    for (bit, one) in STATUS {
        if opened.status.has(one) {
            flags |= bit;
        }
    }
    if opened.written {
        flags |= WRITTEN;
    }
    flags
}

/// `F_SETFL` の値の状態。カーネルは、変えられる旗を取り出す前に 1 を足す。
///
/// # 契約
/// - 後: 1 を足した値の状態 @test(sake-mac flags::tests::setting_flags_adds_one_first)
///
/// 篩型で絞らない: 値はどの値でも (下の 32 ビットだけを読む)
pub(crate) fn set(value: u64) -> Status {
    status(low32(value).wrapping_add(1))
}

#[cfg(test)]
mod tests;
