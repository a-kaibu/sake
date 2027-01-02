//! 木の節と、引き当ての型。

use sake_ordered::BTreeMap;

use crate::{Identity, Refusal};
use crate::descriptors::Unnamed;
use crate::directory::Directory;
use crate::name::Name;
use crate::namespace::Namespace;
use crate::processes::Process;
use crate::program::Program;
use crate::shown::Device;
use crate::times::Times;

use super::{NodeId, Told};
use super::mounts::Spot;

/// ものの中身。ファイルの内容は置き場所が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory(Box<Directory>),
    /// シンボリックリンクと、その指す名前。
    Link(Box<[u8]>),
    /// 指す先が、動いているプロセスで決まるリンク。
    Magic(Magic),
    /// 文字の装置。
    Device(Device),
    /// 名前つきパイプ。内容は開いている間だけ、開いたものの表が持つ。
    Fifo,
    /// ソケットの節。開くことはできない。
    Socket,
    /// OS の層の様子を書いた `/proc` のファイル。内容は持たず、読むときに OS の層が作る。
    Told(Told),
    /// 名前空間そのもの (nsfs)。内容は持たない。
    Namespace(Namespace),
}

/// 動いているプロセスで指す先の決まるリンク。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Magic {
    /// 呼んだ利用者がたどれも読めもしない、他の利用者のプロセスのリンク。
    Guarded,
    /// 今のプロセスの番号 (`/proc/self`)。
    Current,
    /// 今のスレッドのディレクトリ (`/proc/thread-self`)。
    CurrentThread,
    /// プロセスの動かしているプログラム (`/proc/<番号>/exe`)。名前を通らずに、ファイルそのものを指す。
    Program(Process),
    /// プロセスの今のディレクトリ (`/proc/<番号>/cwd`)。名前を通らずに、ディレクトリそのものを指す。
    Place(Process),
    /// プロセスの根のディレクトリ (`/proc/<番号>/root`)。どのプロセスも木の根。
    Root(Process),
    /// 記述子の開いた先 (`/proc/<番号>/fd/<記述子>`)。名前を通らずに、開いた先そのものを指す。
    Descriptor(Held),
    /// プロセスの属する名前空間 (`/proc/<番号>/ns/<種類>`)。
    Namespace(Namespace),
    /// まだ何も指していないリンク (番号 1 の生まれていない `ns/pid_for_children`)。
    Unborn,
}

/// 記述子の開いた先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// 木の中のもの。
    Node {
        /// 指すもの。
        node: NodeId,
        /// 開いたもの (引いた名前を覚えている)。
        description: u64,
    },
    /// 名前の無いもの。
    Unnamed(Unnamed),
}

/// ものを作った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// プログラム。
    User,
    /// カーネルが装置を見せるために作ったディレクトリ (`/dev`)。知っている名前だけがあり、大きさと時刻は持たない。
    Devices,
    /// カーネルがプロセスを見せるために作ったもの (`/proc` の下)。知っている名前だけがある。
    Processes,
    /// カーネルが設定を見せるために作ったもの (`/proc/sys` の下)。知っている名前だけがあり、ディレクトリのリンク数は 1。
    Settings,
    /// プログラムの作る `/dev/shm` の tmpfs。根の木とは別の所で、中に作るものも同じ所。
    Shared,
    /// プロセスの記述子のディレクトリ (`/proc/<番号>/fd`)。在る記述子の番号だけがある。
    Descriptors(Process),
    /// `/proc/<番号>/fdinfo`。
    Details(Process),
    /// プロセスのスレッドのディレクトリ (`/proc/<番号>/task`)。在るスレッドの番号だけがある。
    Threads,
    /// 一つのスレッドのディレクトリ (`/proc/<番号>/task/<番号>`)。
    Thread,
    /// プロセスの名前空間のディレクトリ (`/proc/<番号>/ns`)。並ぶ名前の他は無い。
    NamespaceLinks,
    /// 名前空間そのものを置く所 (nsfs)。
    Namespaces,
    /// カーネルが機械の様子を見せるために作ったもの (`/sys` の下)。
    System,
    /// `mount` で繋いだ tmpfs と、その番号。
    Temporary(u32),
}

/// 木の中の一つのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) body: Body,
    pub(crate) mode: u16,
    pub(crate) owner: Identity,
    /// 指す名前の数。ディレクトリは 1 で、消すと 0。
    pub(super) names: u64,
    pub(super) times: Times,
    /// 使っているものの数: 開いたもの、今のディレクトリ、中のディレクトリの `..`、動いているプログラム。
    pub(super) holds: u64,
    /// 名前を持たずに作った (`O_TMPFILE`) ファイルで、まだ初めの名前を付けられる。
    pub(super) adoptable: bool,
    /// 作った者。
    pub(crate) origin: Origin,
    /// 読んだ時刻をまだ残していない (macOS)。
    pub(super) unnoted: bool,
    /// 拡張属性。名前と値。
    pub(crate) attributes: BTreeMap<Box<[u8]>, Box<[u8]>>,
}

/// たどった名前の最後の区切り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Last {
    /// 普通の名前。
    Named(Name),
    /// `.`。
    Here,
    /// `..`。
    Up,
    /// 根のディレクトリそのもの (`/`)。
    Root,
    /// 長すぎる名前と、それを探したときの理由 ([`End::Parent`] だけ)。
    Long(Refusal),
    /// 作れない名前。探せば無く、作れば断る。
    Unusable,
    /// 動いているプログラムを指すリンクと、そのプログラム。
    Program(Program),
    /// 記述子の開いた先を指すリンクと、開いたときに引いた名前。
    Opened(Program),
}

/// 名前の最後の区切りの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// シンボリックリンクならたどる。
    Follow,
    /// シンボリックリンクは、後ろに `/` があるときだけたどる。
    Keep,
    /// たどらず、後ろの `/` は呼ぶ側が見る。
    Parent,
    /// ファイルを作るためにたどる。後ろに `/` があれば断る。
    Create,
    /// 在れば断るファイルを作る。たどらず、後ろに `/` があれば断る。
    New,
}

/// 名前の導いた所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// 最後の区切りを探したディレクトリ。
    pub(crate) parent: Spot,
    /// 最後の区切り。
    pub(crate) last: Last,
    /// その指すもの。
    pub(crate) node: Option<Spot>,
    /// 名前が `/` で終わったか。
    pub(crate) slash: bool,
}
