//! `setns` の判断。引数の形と、名前空間に入ってよいか。順は Linux の `kernel/nsproxy.c` の通り。

use crate::errno::Errno;
use crate::namespace::Kind;

/// 全ての種類の旗。
const EVERY: u32 = 0x80 | 0x0002_0000 | 0x0200_0000 | 0x0400_0000 | 0x0800_0000 | 0x1000_0000 | 0x2000_0000 | 0x4000_0000;

/// 名前空間の記述子を渡した `setns` の、入る種類の旗。`nstype` は呼んだ側の渡した種類。
///
/// # 契約
/// - 拒む: `nstype` が 0 でなく記述子の種類と違えば EINVAL
/// - 後: 記述子の種類の旗 @test(sake-linux-core setns::tests::a_descriptor_names_its_own_kind)
pub const fn named(nstype: u32, kind: Kind) -> Result<u32, Errno> {
    if nstype != 0 && nstype != kind.flag() { Err(Errno::Invalid) } else { Ok(kind.flag()) }
}

/// pidfd を渡した `setns` の、入る種類の旗。
///
/// # 契約
/// - 拒む: 旗が無いか、名前空間でない旗があれば EINVAL
/// - 後: 旗そのまま @test(sake-linux-core setns::tests::a_process_takes_namespace_flags)
pub const fn chosen(flags: u32) -> Result<u32, Errno> {
    if flags == 0 || flags & !EVERY != 0 { Err(Errno::Invalid) } else { Ok(flags) }
}

/// 利用者の名前空間に入る時の事情。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejoining {
    /// もう居る名前空間。
    pub there: bool,
    /// プロセスにスレッドが他に無い。
    pub alone: bool,
    /// 入る先の名前空間の権限を持つ。
    pub capable: bool,
}

/// 利用者の名前空間に入ってよいか。
///
/// # 契約
/// - 拒む: もう居るか、スレッドが他にあれば EINVAL、権限が無ければ EPERM
pub const fn user(asked: Rejoining) -> Result<(), Errno> {
    if asked.there || !asked.alone {
        Err(Errno::Invalid)
    } else if !asked.capable {
        Err(Errno::NotPermitted)
    } else {
        Ok(())
    }
}

/// 利用者の名前空間が持つ名前空間に入る時の権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 入る先の持ち主の名前空間の権限を持つ。
    pub over_target: bool,
    /// 呼んだプロセス (利用者の名前空間にも入るなら入った後) が、今の利用者の名前空間の権限を持つ。
    pub over_own: bool,
}

/// `kind` の名前空間に入ってよいか。`alone` はプロセスにスレッドが他に無い。
///
/// # 契約
/// - 拒む: 時刻の名前空間はスレッドが他にあれば EUSERS、繋いだ所の名前空間は EINVAL、二つの権限のどちらかが無ければ EPERM
pub fn owned(kind: Kind, alone: bool, entry: Entry) -> Result<(), Errno> {
    if kind == Kind::Time && !alone {
        Err(Errno::TooManyUsers)
    } else if kind == Kind::Mount && !alone {
        Err(Errno::Invalid)
    } else if !(entry.over_target && entry.over_own) {
        Err(Errno::NotPermitted)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
