//! 名前空間の記述子への `ioctl` (`include/uapi/linux/nsfs.h`)。答えは普通の利用者で測った
//! (`guest/linux/namespaces.h`、`guest/linux/uts.h`)。持ち主や親の利用者の名前空間は、呼んだプロセスの名前空間かその中にあるときだけ見せる。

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

/// PID の名前空間の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PidSpace {
    /// 始めのもの。
    Initial,
    /// この番号の、後から作ったもの。
    Made(u32),
}

/// 問いの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// この値を返す。
    Value(u32),
    /// 持ち主の利用者の名前空間を開いた記述子を返す。
    OpenOwner,
    /// この PID の名前空間を開いた記述子を返す。
    OpenPids(PidSpace),
    /// この利用者の番号を、引数の番地へ書く。
    WriteUser(u32),
}

/// 問われた名前空間と、呼んだプロセスの関わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    /// 持ち主 (利用者の名前空間なら親) の利用者の名前空間があって、呼んだプロセスの名前空間かその中か。
    pub visible: bool,
    /// 利用者の名前空間を作った利用者の、呼んだプロセスから見た番号。
    pub owner_user: u32,
    /// PID の名前空間の親。呼んだプロセスの名前空間でもその中でもなければ `None`。
    pub parent_pids: Option<PidSpace>,
}

/// `kind` の名前空間への問い `query` の答え。
///
/// # 契約
/// - 拒む: 見せられない持ち主と親は EPERM。親は、利用者と PID の名前空間だけが持ち、他は EINVAL。
///   持ち主の番号は利用者の名前空間だけが答え、他は EINVAL
/// - 後: 種類は `clone` の旗、持ち主の番号は `related` のもの @test(sake-linux-core namespace::tests::each_kind_answers_as_linux_did)
pub const fn answer(query: Query, kind: Kind, related: Relation) -> Result<Reply, Errno> {
    match (query, kind) {
        (Query::Kind, _) => Ok(Reply::Value(kind.flag())),
        (Query::Parent, Kind::Pid) => match related.parent_pids {
            Some(parent) => Ok(Reply::OpenPids(parent)),
            None => Err(Errno::NotPermitted),
        },
        (Query::Owner, _) | (Query::Parent, Kind::User) => {
            if related.visible {
                Ok(Reply::OpenOwner)
            } else {
                Err(Errno::NotPermitted)
            }
        }
        (Query::OwnerUser, Kind::User) => Ok(Reply::WriteUser(related.owner_user)),
        (Query::Parent | Query::OwnerUser, _) => Err(Errno::Invalid),
    }
}

#[cfg(test)]
mod tests;
