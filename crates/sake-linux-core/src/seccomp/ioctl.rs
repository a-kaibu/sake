//! 通知の記述子への ioctl の番号と引数の読み。

use crate::errno::Errno;
use super::data::Data;
use super::notify::NOTICE_BYTES;

/// `SECCOMP_IOCTL_NOTIF_RECV`。
const RECEIVE: u32 = 0xc050_2100;
/// `SECCOMP_IOCTL_NOTIF_SEND`。
const SEND: u32 = 0xc018_2101;
/// `SECCOMP_IOCTL_NOTIF_ID_VALID` と、向きを誤った始めの番号。
const VALID: [u32; 2] = [0x4008_2102, 0x8008_2102];
/// `SECCOMP_IOCTL_NOTIF_SET_FLAGS`。
const SET_FLAGS: u32 = 0x4008_2104;
/// `SECCOMP_IOCTL_NOTIF_ADDFD` の番号から、向きと長さを除いたもの。
const ADD: u32 = 0x2103;
/// 番号の長さの欄を除くビット。
const WITHOUT_SIZE: u32 = !0xffff_0000;
/// `struct seccomp_notif_addfd` の初版の長さ。
const ADD_BYTES: usize = 24;
/// 引数の長さの上限 (ページ)。
const PAGE: usize = 4096;
/// `O_CLOEXEC`。
const CLOSE_ON_EXEC: u32 = 0o200_0000;
/// `SECCOMP_ADDFD_FLAG_SETFD`。
const SET_NUMBER: u32 = 1;
/// `SECCOMP_ADDFD_FLAG_SEND`。
const REPLY: u32 = 2;

/// ioctl の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// 知らせを受け取る。
    Receive,
    /// 答える。
    Send,
    /// 知らせがまだ生きているかを尋ねる。
    Valid,
    /// 起こし方の旗を決める。
    SetFlags,
    /// 記述子を呼んだ側に置く。引数の長さは `size`。
    Add {
        /// 引数の長さ。
        size: usize,
    },
}

impl Command {
    /// ioctl の番号 `command` の命令。知らない番号は無し (EINVAL)。
    ///
    /// # 契約
    /// - 後: 向きと長さまで合う番号だけが命令。ADDFD は長さを問わない @test(sake-linux-core seccomp::ioctl::tests::commands_are_recognised)
    #[must_use]
    pub fn classified(command: u32) -> Option<Command> {
        match command {
            RECEIVE => Some(Command::Receive),
            SEND => Some(Command::Send),
            SET_FLAGS => Some(Command::SetFlags),
            _ if VALID.contains(&command) => Some(Command::Valid),
            _ if command & WITHOUT_SIZE == ADD => {
                let [_, _, low, high] = command.to_le_bytes();
                Some(Command::Add { size: usize::from(u16::from_le_bytes([low, high & 0x3f])) })
            }
            _ => None,
        }
    }
}

/// `struct seccomp_notif_addfd` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adding {
    /// 知らせの番号。
    pub id: u64,
    /// 呼ぶ側の記述子。
    pub source: u32,
    /// 置く番号 (`SETFD` が無ければ空いている番号)。
    pub at: Option<u32>,
    /// exec で閉じる。
    pub close_on_exec: bool,
    /// 置いた番号を呼び出しの答えにする (`SEND`)。
    pub replies: bool,
}

impl Adding {
    /// 引数の長さ `size` が受けられるか。
    ///
    /// # 契約
    /// - 拒む: 初版より短いか、1 ページ以上なら EINVAL
    /// - 後: 受けられる @test(sake-linux-core seccomp::ioctl::tests::additions_are_parsed)
    pub const fn sized(size: usize) -> Result<(), Errno> {
        if size < ADD_BYTES || size >= PAGE { Err(Errno::Invalid) } else { Ok(()) }
    }

    /// 引数のバイト列を読む。
    ///
    /// # 契約
    /// - 拒む: 24 より後ろに 0 でないバイトがあれば E2BIG、知らない旗か、SETFD でない番号の指定は EINVAL
    /// - 後: 欄の値 @test(sake-linux-core seccomp::ioctl::tests::additions_are_parsed)
    pub fn parsed(bytes: &[u8]) -> Result<Adding, Errno> {
        let Some((fields, rest)) = bytes.split_first_chunk::<ADD_BYTES>() else { return Err(Errno::Invalid) };
        if rest.iter().any(|byte| *byte != 0) {
            return Err(Errno::ArgumentsTooLong);
        }
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x] = *fields;
        let id = u64::from_le_bytes([a, b, c, d, e, f, g, h]);
        let flags = u32::from_le_bytes([i, j, k, l]);
        let source = u32::from_le_bytes([m, n, o, p]);
        let number = u32::from_le_bytes([q, r, s, t]);
        let number_flags = u32::from_le_bytes([u, v, w, x]);
        if number_flags & !CLOSE_ON_EXEC != 0 || flags & !(SET_NUMBER | REPLY) != 0 || (number != 0 && flags & SET_NUMBER == 0) {
            return Err(Errno::Invalid);
        }
        Ok(Adding { id, source, at: (flags & SET_NUMBER != 0).then_some(number), close_on_exec: number_flags != 0, replies: flags & REPLY != 0 })
    }
}

/// 受け取った知らせの `struct seccomp_notif`。
///
/// # 契約
/// - 後: 番号、スレッド、旗 0、呼び出しの番号・構え・番地・引数の順 @test(sake-linux-core seccomp::ioctl::tests::notices_are_laid_out)
#[must_use]
pub fn notice(id: u64, thread: u32, data: &Data) -> [u8; NOTICE_BYTES] {
    let mut bytes = [0; NOTICE_BYTES];
    let words = id
        .to_le_bytes()
        .into_iter()
        .chain(thread.to_le_bytes())
        .chain(0_u32.to_le_bytes())
        .chain(data.number.to_le_bytes())
        .chain(data.architecture.to_le_bytes())
        .chain(data.pointer.to_le_bytes())
        .chain(data.arguments.into_iter().flat_map(u64::to_le_bytes));
    for (to, from) in bytes.iter_mut().zip(words) {
        *to = from;
    }
    bytes
}

#[cfg(test)]
mod tests;
