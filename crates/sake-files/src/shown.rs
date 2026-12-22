//! `stat` の示すもの。

use crate::Identity;
use crate::times::Times;

/// ものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory,
    /// シンボリックリンク。
    Link,
}

/// `stat` の示すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    /// 番号 (inode)。
    pub number: u64,
    /// 種類。
    pub kind: Kind,
    /// 権限。
    pub mode: u16,
    /// リンク数。
    pub links: u64,
    /// 持ち主。
    pub owner: Identity,
    /// 大きさ。
    pub size: u64,
    /// 内容を置いている所のバイト数。
    pub held: u64,
    /// 時刻。
    pub times: Times,
}

/// 開いたものの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 木の中のもの。
    Node(Stat),
    /// パイプ。
    Pipe {
        /// パイプごとに違う番号。
        number: u64,
        /// 権限の下の 12 ビット。
        mode: u16,
        /// 入っているバイト数。
        waiting: usize,
        /// 時刻。
        times: Times,
    },
    /// 外の口。番号は OS の層が付けたもの。
    Outside(u32),
}
