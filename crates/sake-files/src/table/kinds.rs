//! 開いた物の中身の型。

use sake_net_core::inet::{Endpoint, Group};
use sake_net_core::local::Shut;

use crate::route::RouteKind;
use crate::rules::Identity;
use crate::shown::SocketKind;
use crate::times::{Time, Times};
use crate::tree::NodeId;

/// ソケットの相手として覚える、プロセスの資格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// プロセスの番号。
    pub process: u32,
    /// 利用者とグループ。
    pub identity: Identity,
}

/// TCP のソケットに頼んだ設定。ループバックの通信では値の他に観察できる違いは無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcpOptions {
    /// 小さな送りをまとめない。
    pub no_delay: bool,
    /// 生きているかの確かめを始めるまでの秒。
    pub idle_seconds: u32,
    /// 確かめの間隔の秒。
    pub interval_seconds: u32,
    /// 確かめの回数。
    pub probes: u32,
}

impl Default for TcpOptions {
    fn default() -> TcpOptions {
        TcpOptions { no_delay: false, idle_seconds: 7200, interval_seconds: 75, probes: 9 }
    }
}

/// ソケットのファイルとしての状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Socket {
    pub(crate) kind: SocketKind,
    /// 権限。
    pub(crate) mode: u16,
    /// 時刻。作った時刻は残らない (Linux の sockfs はどれも 0 で始まる)。
    pub(crate) times: Times,
    /// つながる前に閉じた向き。
    pub(crate) shut: Shut,
    /// 番地の使い回しを頼んだ (`SO_REUSEADDR`)。
    pub(crate) reuse: bool,
    /// port を分け合う組の頼み。
    pub(crate) group: Group,
    /// 相手が居るかの確かめを頼んだ (`SO_KEEPALIVE`)。ループバックの相手は消えずに居なくならないので、観察できるのはこの値だけ。
    pub(crate) keepalive: bool,
    /// 届かなかった知らせを、相手を決めていなくても受ける (`IP_RECVERR`)。
    pub(crate) reports: bool,
    /// 相手の資格 (`SO_PEERCRED`)。組を作ったか、待ち受けたか、つないだときに決まり、後で替わらない。
    pub(crate) peer: Option<Credentials>,
    /// TCP の設定。
    pub(crate) tcp: TcpOptions,
}

impl Socket {
    /// 作ったばかりの `kind` のソケット。
    pub(super) fn new(kind: SocketKind) -> Socket {
        Socket { kind, mode: SOCKET_MODE, times: Times::new(Time::default()), shut: Shut::default(), reuse: false, group: Group::Alone, keepalive: false, reports: false, peer: None, tcp: TcpOptions::default() }
    }
}

/// 問い合わせのソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    pub(super) socket: Socket,
    /// 番号 (決まっていなければ 0)。
    pub(super) port: u32,
    pub(crate) kind: RouteKind,
}

/// ソケットの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bound {
    /// `sockaddr_un` の種類より後ろ。
    pub(crate) path: Vec<u8>,
    /// 名前の引き方。
    pub(crate) claim: Claim,
}

/// 名前の引き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// ファイルの名前で、この節。
    Node(NodeId),
    /// ファイルの無い名前。
    Abstract,
    /// 待ち受けるソケットの名前を引き継いだ、受け付けの側。名前で引けない。
    Inherited,
}

impl Bound {
    /// ファイルの名前なら、その節。
    pub(crate) const fn node(&self) -> Option<NodeId> {
        match self.claim {
            Claim::Node(node) => Some(node),
            Claim::Abstract | Claim::Inherited => None,
        }
    }
}

/// つながった端の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Linked {
    pub(crate) local: Endpoint,
    pub(crate) remote: Endpoint,
}

/// 選ぶ名前の番号の数 (16 進の 5 桁)。
pub(super) const ANY_NAMES: u32 = 0x10_0000;

/// 作ったソケットの権限。
const SOCKET_MODE: u16 = 0o777;
