//! `stat` の示すもの。

use sake_net_core::local::SocketLink;
use crate::Identity;
use crate::volume::Mounted;
use crate::times::Times;

/// パイプかソケットの `id` の inode 番号。
///
/// # 契約
/// - 後: 外の口の番号と重ならない @test(processes_behave_like_linux)
#[must_use]
pub const fn pipe_number(id: u64) -> u64 {
    id.saturating_add(4)
}

/// 外の口 `number` の inode 番号。
///
/// # 契約
/// - 後: 0 でない @test(processes_behave_like_linux)
#[must_use]
pub fn outside_number(number: u32) -> u64 {
    u64::from(number).saturating_add(1)
}

/// ものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory,
    /// シンボリックリンク。
    Link,
    /// 文字の装置。読み書きの意味は OS の層が持つ。
    Device(Device),
    /// 名前つきパイプ。
    Fifo,
    /// ソケットの節。
    Socket,
}

/// どの OS にもある、記憶を持たない装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// 書いたものを捨て、読むと終わり (`/dev/null`)。
    Null,
    /// 0 を読ませ、書いたものを捨てる (`/dev/zero`)。
    Zero,
    /// 0 を読ませ、書くと空きが無い (`/dev/full`)。
    Full,
    /// 乱数を読ませる (`/dev/random`)。
    Random,
    /// 乱数を読ませる (`/dev/urandom`)。
    Urandom,
    /// カーネルの記録 (`/dev/kmsg`)。特権の無い利用者は、読むために開けない。
    KernelLog,
    /// 開くと疑似端末の元側になる (`/dev/ptmx`)。
    Ptmx,
    /// 開いたプロセスの制御端末 (`/dev/tty`)。
    Tty,
    /// 疑似端末の従属側 (`/dev/pts/N`)。
    Terminal(u32),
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
    /// 置かれている所。
    pub mounted: Mounted,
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
    /// どの名前も持たない、番号を共にする節 (Linux の anon_inode)。数を数える口が指す。
    Anonymous,
    /// 利用者とカーネルが分け合う輪の節。作った利用者のもので、一つずつ別の inode。
    Ring {
        /// 輪ごとに違う番号。
        number: u64,
        /// 作った利用者。
        owner: Identity,
    },
    /// 外の口。番号は OS の層が付けたもの。
    Outside(u32),
    /// ソケット。
    Socket {
        /// ソケットごとに違う番号。inode 番号は [`pipe_number`] で作る。
        number: u64,
        /// 権限。
        mode: u16,
        /// 時刻。
        times: Times,
    },
}

/// 開いているソケット一つの様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketRow {
    /// 種類。
    pub kind: SocketKind,
    /// inode 番号。
    pub inode: u64,
    /// つながり。
    pub link: SocketLink,
    /// 待ち受けているか。
    pub listening: bool,
    /// `sockaddr_un` の種類より後ろの名前。無ければ空。
    pub name: Vec<u8>,
}

/// ソケットの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketKind {
    /// 切れ目の無い流れ。
    Stream,
    /// 一つずつの伝文。
    Datagram,
    /// 順番のある一つずつの伝文。
    Packet,
}
