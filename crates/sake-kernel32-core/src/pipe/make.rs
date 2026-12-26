//! CreateNamedPipe の引数と、CreateFile でパイプを開くときの開き方。Windows 実機との照合は sake の guest/npname.c・guest/npstate.c の
//! 縦断試験。

use super::info::{NOWAIT, READ_MESSAGE};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// PIPE_ACCESS_DUPLEX: 両方の向き (下位のビットがサーバーへ、上位がサーバーから)。
const DUPLEX: u32 = 3;
/// FILE_FLAG_FIRST_PIPE_INSTANCE。
pub const FIRST: u32 = 0x8_0000;
/// WRITE_DAC。
const WRITE_DAC: u32 = 0x4_0000;
/// ACCESS_SYSTEM_SECURITY。
const SYSTEM_SECURITY: u32 = 0x100_0000;
/// FILE_FLAG_OVERLAPPED。
pub const OVERLAPPED: u32 = 0x4000_0000;
/// FILE_FLAG_WRITE_THROUGH。
const WRITE_THROUGH: u32 = 0x8000_0000;
/// PIPE_TYPE_MESSAGE。
pub const MESSAGE: u32 = 4;
/// PIPE_REJECT_REMOTE_CLIENTS。
pub const LOCAL: u32 = 8;

/// CreateNamedPipe が引数を拒む理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 引数の誤り (ERROR_INVALID_PARAMETER)。
    Parameter,
    /// 監査の記録を変える権利が無い (ERROR_PRIVILEGE_NOT_HELD)。
    Privilege,
}

/// CreateNamedPipe の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 開き方 (PIPE_ACCESS_* と FILE_FLAG_*)。
    pub open: u32,
    /// 作りと読み方 (PIPE_*)。
    pub mode: u32,
    /// 同じ名前の端の数の上限。
    pub most: u32,
}

/// CreateNamedPipe の開き方・作り・数の引数を確かめる。
///
/// # 契約
/// - 拒む: 作れる引数なら `None`
/// - 後: 向きが無いか、知らないビットか、バイトのパイプのメッセージの読み方か、1 から 255 の外の数なら引数の誤り、ACCESS_SYSTEM_SECURITY なら権利が無い @kani(named_pipe_arguments) @test(arguments_match_the_bitwise_check)
///
/// 篩型で絞らない: 引数はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn refused(Asked { open, mode, most }: Asked) -> Option<Refused> {
    let unknown = open & !(DUPLEX | FIRST | WRITE_DAC | SYSTEM_SECURITY | OVERLAPPED | WRITE_THROUGH) != 0 || mode & !(NOWAIT | READ_MESSAGE | MESSAGE | LOCAL) != 0;
    if unknown || open & DUPLEX == 0 || mode & (MESSAGE | READ_MESSAGE) == READ_MESSAGE || most == 0 || most > 255 {
        Some(Refused::Parameter)
    } else if open & SYSTEM_SECURITY != 0 {
        Some(Refused::Privilege)
    } else {
        None
    }
}

/// CreateFile の開き方 `how` で在るパイプを開くとき、在ったことを知らせるか。
///
/// # 契約
/// - 拒む: CREATE_NEW・CREATE_ALWAYS・OPEN_EXISTING・OPEN_ALWAYS の他は `None`
/// - 後: OPEN_ALWAYS だけが知らせる @kani(named_pipe_arguments) @test(only_open_always_tells_of_the_pipe)
///
/// 篩型で絞らない: 開き方はどの値でも (比べるだけ)
#[must_use]
pub const fn tells_existing(how: u32) -> Option<bool> {
    match how {
        1..=3 => Some(false),
        4 => Some(true),
        _ => None,
    }
}
