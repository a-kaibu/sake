//! 名前空間の記述子への `ioctl` (`include/uapi/linux/nsfs.h`)。答えは普通の利用者で測った
//! (`guest/linux/namespaces.h`)。どのプロセスも起動のときからの名前空間に居る。

use crate::errno::Errno;

/// 名前空間の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// cgroup。
    Cgroup,
    /// IPC。
    Ipc,
    /// 繋いだ所。
    Mount,
    /// ネットワーク。
    Network,
    /// プロセスの番号。
    Pid,
    /// 時計。
    Time,
    /// 利用者。
    User,
    /// 機械の名前。
    Uts,
}

impl Kind {
    /// この種類を作る `clone` の旗。
    #[must_use]
    pub const fn flag(self) -> u32 {
        match self {
            Kind::Time => 0x80,
            Kind::Mount => 0x0002_0000,
            Kind::Cgroup => 0x0200_0000,
            Kind::Uts => 0x0400_0000,
            Kind::Ipc => 0x0800_0000,
            Kind::User => 0x1000_0000,
            Kind::Pid => 0x2000_0000,
            Kind::Network => 0x4000_0000,
        }
    }
}

/// 名前空間の記述子への問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    /// `NS_GET_USERNS`。
    Owner,
    /// `NS_GET_PARENT`。
    Parent,
    /// `NS_GET_NSTYPE`。
    Kind,
    /// `NS_GET_OWNER_UID`。
    OwnerUser,
}

/// `ioctl` の命令 `command` の問い。
///
/// # 契約
/// - 後: 名前空間の問いでなければ `None` @test(sake-linux-core namespace::tests::only_four_commands_ask)
#[must_use]
pub const fn query(command: u32) -> Option<Query> {
    match command {
        0xB701 => Some(Query::Owner),
        0xB702 => Some(Query::Parent),
        0xB703 => Some(Query::Kind),
        0xB704 => Some(Query::OwnerUser),
        _ => None,
    }
}

/// 問いの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// この値を返す。
    Value(u32),
    /// 持ち主の利用者の名前空間を開いた記述子を返す。
    OpenOwner,
    /// この利用者の番号を、引数の番地へ書く。
    WriteUser(u32),
}

/// 起動のときからある `kind` の名前空間への問い `query` の答え。
///
/// # 契約
/// - 拒む: 始めの利用者の名前空間には持ち主が無く EPERM。親は、利用者と PID の名前空間だけが持ち (始めのものは見せず EPERM)、他は EINVAL。
///   持ち主の番号は利用者の名前空間だけが答え、他は EINVAL
/// - 後: 種類は `clone` の旗、持ち主の番号は root の 0 @test(sake-linux-core namespace::tests::each_kind_answers_as_linux_did)
pub const fn answer(query: Query, kind: Kind) -> Result<Reply, Errno> {
    match (query, kind) {
        (Query::Kind, _) => Ok(Reply::Value(kind.flag())),
        (Query::Owner | Query::Parent, Kind::User) | (Query::Parent, Kind::Pid) => Err(Errno::NotPermitted),
        (Query::Owner, _) => Ok(Reply::OpenOwner),
        (Query::OwnerUser, Kind::User) => Ok(Reply::WriteUser(0)),
        (Query::Parent | Query::OwnerUser, _) => Err(Errno::Invalid),
    }
}

#[cfg(test)]
mod tests;
