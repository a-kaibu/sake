//! ソケットの名前と相手、受け付けと伝文の旗。

use super::*;

/// 相手の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name<'a> {
    /// ファイルの名前 (終わりの 0 より前)。
    Path(&'a [u8]),
    /// ファイルの無い名前 (先頭が 0)。
    Abstract(&'a [u8]),
}

/// `connect` の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer<'a> {
    /// 相手を外す (伝文のソケットに `AF_UNSPEC`)。
    Nobody,
    /// 名前の指す相手。
    Named(Name<'a>),
}

/// `kind` のソケットに渡した `connect` の番地のバイト列 `address` の行き先。
///
/// # 契約
/// - 拒む: 伝文のソケットで種類の 2 バイトも無ければ EINVAL、他は [`name`] と同じ
/// - 後: 伝文のソケットの `AF_UNSPEC` は相手を外す @test(sake-linux-core socket::tests::only_a_datagram_socket_forgets_its_peer)
pub fn peer(kind: Kind, address: &[u8]) -> Result<Peer<'_>, Errno> {
    let Some((family, _)) = address.split_first_chunk::<2>() else { return Err(Errno::Invalid) };
    if kind == Kind::Datagram && u32::from(u16::from_le_bytes(*family)) == UNSPECIFIED {
        return Ok(Peer::Nobody);
    }
    name(address).map(Peer::Named)
}

/// `accept4` の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepting {
    /// exec で閉じる。
    pub close_on_exec: bool,
    /// 待たない。
    pub nonblocking: bool,
}

/// `accept4` の旗を読む。知らない旗があれば `None`。
///
/// # 契約
/// - 後: SOCK_CLOEXEC と SOCK_NONBLOCK だけを読む @test(sake-linux-core socket::tests::the_type_carries_the_flags)
#[must_use]
pub const fn accepting(flags: u32) -> Option<Accepting> {
    if flags & !(NONBLOCK | CLOSE_ON_EXEC) != 0 {
        return None;
    }
    Some(Accepting { close_on_exec: flags & CLOSE_ON_EXEC != 0, nonblocking: flags & NONBLOCK != 0 })
}

/// `send`・`recv` の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// 読んだことにしない。
    pub peek: bool,
    /// この呼び出しは待たない。
    pub nonblocking: bool,
    /// SIGPIPE を送らない。
    pub quiet: bool,
    /// 切り詰めても全体の長さを答える (伝文のソケットだけ)。
    pub whole: bool,
    /// 流れは、頼んだ長さが揃うまで受ける。
    pub wait_all: bool,
}

/// MSG_PEEK。
pub(super) const PEEK: u32 = 2;

/// MSG_TRUNC。
pub(super) const TRUNCATE: u32 = 0x20;

/// MSG_WAITALL。
pub(super) const WAIT_ALL: u32 = 0x100;

/// MSG_DONTWAIT。
pub(super) const DONT_WAIT: u32 = 0x40;

/// MSG_NOSIGNAL。
pub(super) const NO_SIGNAL: u32 = 0x4000;

/// MSG_MORE (AF_UNIX では何も変えない)。
pub(super) const MORE: u32 = 0x8000;

/// MSG_CMSG_CLOEXEC。
const CONTROL_CLOSE_ON_EXEC: u32 = 0x4000_0000;

/// `recvmsg` の旗のうち、受ける記述子の扱いを分けた答え。受け方は変えず、`msg_flags` にそのまま戻る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receiving {
    /// 受け方の旗。
    pub flags: u32,
    /// `msg_flags` に戻す旗。
    pub returned: u32,
}

/// `recvmsg` の旗を分ける。
///
/// # 契約
/// - 後: MSG_CMSG_CLOEXEC だけを戻す旗に分ける @test(sake-linux-core socket::tests::the_descriptor_flag_comes_back)
#[must_use]
pub const fn receiving(flags: u32) -> Receiving {
    Receiving { flags: flags & !CONTROL_CLOSE_ON_EXEC, returned: flags & CONTROL_CLOSE_ON_EXEC }
}

/// `send`・`recv` の旗を読む。他の旗があれば `None`。
///
/// # 契約
/// - 後: 読むのは MSG_PEEK・MSG_TRUNC・MSG_DONTWAIT・MSG_WAITALL・MSG_NOSIGNAL で、MSG_MORE は何も変えない @test(sake-linux-core socket::tests::the_type_carries_the_flags)
#[must_use]
pub const fn message(flags: u32) -> Option<Message> {
    if flags & !(PEEK | TRUNCATE | DONT_WAIT | NO_SIGNAL | MORE | WAIT_ALL) != 0 {
        return None;
    }
    Some(Message { peek: flags & PEEK != 0, nonblocking: flags & DONT_WAIT != 0, quiet: flags & NO_SIGNAL != 0, whole: flags & TRUNCATE != 0, wait_all: flags & WAIT_ALL != 0 })
}

/// `bind` の番地の指す名前。`None` は、使っていない名前を選ぶ。
///
/// # 契約
/// - 拒む: 種類だけでなく、[`name`] が断る番地なら EINVAL
/// - 後: 種類の 2 バイトだけの AF_UNIX なら `None` @test(sake-linux-core socket::tests::a_name_ends_at_the_first_nul)
pub fn binding(address: &[u8]) -> Result<Option<Name<'_>>, Errno> {
    let local = u16::try_from(LOCAL).map_err(|_| Errno::Invalid)?.to_le_bytes();
    if address == local { Ok(None) } else { name(address).map(Some) }
}

/// `sockaddr_un` のバイト列 `address` の指す名前。
///
/// # 契約
/// - 拒む: 種類の後に何も無いか、長さが `sockaddr_un` を超えるか、種類が AF_UNIX でなければ EINVAL
/// - 後: 先頭が 0 ならその後ろの全部、他は最初の 0 の前まで @test(sake-linux-core socket::tests::a_name_ends_at_the_first_nul)
pub fn name(address: &[u8]) -> Result<Name<'_>, Errno> {
    let limit = usize::try_from(ADDRESS_LIMIT).map_err(|_| Errno::Invalid)?;
    let Some((family, rest)) = address.split_first_chunk::<2>() else { return Err(Errno::Invalid) };
    if address.len() > limit || u32::from(u16::from_le_bytes(*family)) != LOCAL {
        return Err(Errno::Invalid);
    }
    match rest.split_first() {
        None => Err(Errno::Invalid),
        Some((0, abstracted)) => Ok(Name::Abstract(abstracted)),
        Some(_) => {
            let mut length = 0_usize;
            for byte in rest {
                if *byte == 0 {
                    break;
                }
                length = length.saturating_add(1);
            }
            Ok(Name::Path(rest.split_at(length).0))
        }
    }
}
