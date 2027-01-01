//! 名前空間。`/proc/<番号>/ns` のリンクの指すものと、それを開いた記述子。
//!
//! 一つの名前空間は、名前を持たない節 (Linux の nsfs の inode) 一つで、木が持ち続ける。

use crate::store::Store;
use crate::table::{Access, Opened, Status, Target};
use crate::tree::{Body, NodeId};
use crate::{Answer, Files};

/// 名前空間の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Space {
    /// cgroup。
    Cgroup,
    /// System V の IPC と POSIX のメッセージ列。
    Ipc,
    /// 繋いだ所。
    Mount,
    /// ネットワーク。
    Network,
    /// プロセスの番号。
    Pid,
    /// 起動からの時計。
    Time,
    /// 利用者と権限。
    User,
    /// 機械と領域の名前。
    Uts,
}

impl Space {
    /// リンクの指す名前の頭。
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Space::Cgroup => "cgroup",
            Space::Ipc => "ipc",
            Space::Mount => "mnt",
            Space::Network => "net",
            Space::Pid => "pid",
            Space::Time => "time",
            Space::User => "user",
            Space::Uts => "uts",
        }
    }

    /// 始めの名前空間の番号 (Linux の起動の直後の値)。
    const fn first(self) -> u32 {
        match self {
            Space::Mount => 4_026_531_832,
            Space::Network => 4_026_531_833,
            Space::Time => 4_026_531_834,
            Space::Cgroup => 4_026_531_835,
            Space::Pid => 4_026_531_836,
            Space::User => 4_026_531_837,
            Space::Uts => 4_026_531_838,
            Space::Ipc => 4_026_531_839,
        }
    }
}

/// 一つの名前空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Namespace {
    /// 種類。
    pub space: Space,
    /// 番号。`/proc/<番号>/ns` のリンクの `[` と `]` の間と、`stat` の inode の番号。
    pub number: u32,
}

impl Namespace {
    /// 起動のときからある、`space` の名前空間。
    #[must_use]
    pub const fn initial(space: Space) -> Namespace {
        Namespace { space, number: space.first() }
    }

    /// `/proc/<番号>/ns` のリンクの指す名前。
    pub(crate) fn text(self) -> Vec<u8> {
        format!("{}:[{}]", self.space.word(), self.number).into_bytes()
    }
}

/// `/proc/<番号>/ns` の中の名前と種類。Linux の並べる順。
pub(crate) const LINKS: [(&[u8], Space); 10] = [
    (b"net", Space::Network),
    (b"uts", Space::Uts),
    (b"ipc", Space::Ipc),
    (b"pid", Space::Pid),
    (b"pid_for_children", Space::Pid),
    (b"user", Space::User),
    (b"mnt", Space::Mount),
    (b"cgroup", Space::Cgroup),
    (b"time", Space::Time),
    (b"time_for_children", Space::Time),
];

impl<S: Store> Files<S> {
    /// `id` が名前空間の節か。Linux の nsfs の inode は書き換えられない印を持ち、権限も持ち主も属性も変えられない。
    pub(crate) fn immutable(&self, id: NodeId) -> Answer<bool> {
        Ok(matches!(self.tree.node(id)?.body, Body::Namespace(_)))
    }

    /// 名前空間 `namespace` を読む向きに開いた記述子。
    ///
    /// # 契約
    /// - 拒む: 記述子の空きが無ければ `Refusal`、どのプロセスも見せていない名前空間なら内部の食い違い
    /// - 後: 空いていた最も小さい記述子が、名前空間を指す @test(namespaces_look_like_linux)
    pub fn open_namespace(&mut self, namespace: Namespace, close_on_exec: bool) -> Answer<i32> {
        let id = self.tree.namespace_node(namespace)?;
        let fd = self.table.lowest(0)?;
        self.tree.hold(id);
        self.table.open(fd, Target::Node(id), Opened { access: Access::Read, status: Status::NONE, written: false, kept: 0 }, close_on_exec)?;
        Ok(fd)
    }

    /// 開いた記述子 (どのプロセスのものも、送っている途中のものも) の指す `space` の名前空間の番号。
    ///
    /// # 契約
    /// - 後: 閉じれば並ばない @test(namespaces_look_like_linux)
    #[must_use]
    pub fn opened_namespaces(&self, space: Space) -> Vec<u32> {
        self.tree.opened_namespaces().filter(|namespace| namespace.space == space).map(|namespace| namespace.number).collect()
    }

    /// 記述子の指す名前空間。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 名前空間を開いた記述子ならその名前空間、他は `None` @test(namespaces_look_like_linux)
    pub fn namespace_of(&self, fd: i32) -> Answer<Option<Namespace>> {
        let Target::Node(id) = self.table.located(fd)?.target else { return Ok(None) };
        Ok(match self.tree.node(id)?.body {
            Body::Namespace(namespace) => Some(namespace),
            Body::File | Body::Directory(_) | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => None,
        })
    }
}

#[cfg(test)]
mod tests;
