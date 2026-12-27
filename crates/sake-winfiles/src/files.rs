//! ファイルのサービス: 開いているファイル、読み書きの位置、共有の条件、未完了の要求との寿命。
//!
//! 名前の解釈 (パスの書式、大文字と小文字) は Personality と記憶域が行う。ここは、解釈の済んだ
//! 道筋 ([`FoldedPath`]) で同じファイルを見分ける。

mod names;
mod directories;
mod marks;
mod locks;
mod transfer;
mod closing;

mod open_file;

use sake_host::{FoldedPath, Namespace};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

use crate::attributes::Marks;
use crate::stamps::{Stamp, Stamps};

use self::linked::{Linked, Subject};
pub use self::open_file::OpenFile;
use self::security::Securities;

pub mod directory;
pub mod hold;
mod linked;
mod security;
pub mod span;
pub use self::directory::OpenDirectory;
pub use self::hold::{Hold, Usage};
pub use sake_kernel32_core::files::opening::{Access, Obstacle, Opening, SecurityRights, Share};
pub use self::span::Span;

/// 掛かっている錠。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Lock {
    /// 掛けたハンドル。
    #[save(1)]
    owner: FileKey,
    /// 掛けた範囲。
    #[save(2)]
    span: Span,
    /// 掛け方。
    #[save(3)]
    hold: Hold,
}

/// 開いているファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct FileKey(u32);

#[cfg(kani)]
impl FileKey {
    /// 証明で使う番号 `number` のファイルの識別。
    pub const fn proof(number: u32) -> FileKey {
        FileKey(number)
    }
}

/// 書いたか長さを変えたファイルの、閉じたときか長さを変えたときに見える変化。
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Written {
    /// 変わったファイル。
    pub path: FoldedPath,
    /// 大きさが変わったか。
    pub sized: bool,
    /// ARCHIVE が新しく付いたか。
    pub archived: bool,
}

/// ハンドルを閉じたことの、他に伝える変化。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Closing {
    /// 書いたファイルの変化。
    pub written: Option<Written>,
    /// 記憶域から消えたファイル。
    pub removed: Option<FoldedPath>,
}

/// 時刻 `now` に決まった、ファイルの長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    /// 長さ (バイト)。
    pub len: u64,
    /// 時刻 (FILETIME)。
    pub now: u64,
}

/// 開いているファイルの表。
#[derive(Debug, Default, Save)]
pub struct Files {
    #[save(1)]
    open: BTreeMap<FileKey, OpenFile>,
    #[save(2)]
    next: u32,
    /// 開いているファイルの長さ (道筋ごと)。開いたときのホストの長さから始め、書いた分だけ伸ばす。
    #[save(3)]
    lengths: BTreeMap<Subject, u64>,
    /// ゲストが作るか変えた名前の属性 (sake の記憶域は属性を持たないので、実行の間だけ道筋ごとに覚える)。
    #[save(4)]
    marks: BTreeMap<Subject, Marks>,
    /// 名前の時刻と番号 (同じく実行の間だけ覚える)。
    #[save(5)]
    stamps: Stamps,
    /// 範囲の錠と、掛けたハンドル (掛けた順)。ゲストが閉じたハンドルの錠は無い。掛けるゲストは稀なので、開いたファイルごとの欄にしない。
    #[save(6)]
    locks: Vec<Lock>,
    /// 消えると決まり、残りのハンドルが閉じるのを待つファイル。どれも閉じていないハンドルがある。
    #[save(7, absent = BTreeSet::new())]
    vanishing: BTreeSet<FoldedPath>,
    /// 同じ中身を指す名前の組。
    #[save(8, absent = Linked::default())]
    linked: Linked,
    /// 組の名前ごとの、ディレクトリの一覧に出る情報。NTFS はこれを、その名前で触れたときにだけ更新する (guest/linkshare.golden の
    /// list closed・list opened)。
    #[save(9, absent = BTreeMap::new())]
    listed: BTreeMap<FoldedPath, Listed>,
    /// 開いているディレクトリ。鍵はファイルと同じ番号の並び。
    #[save(10, absent = BTreeMap::new())]
    directories: BTreeMap<FileKey, OpenDirectory>,
    /// ゲストが付けたか移した記述子。
    #[save(11, absent = Securities::default())]
    securities: Securities,
}

/// 組の名前の、ディレクトリの一覧に出る情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 覚えていた属性。
    #[save(1)]
    pub marks: Option<Marks>,
    /// 長さ。
    #[save(2)]
    pub len: u64,
    /// 時刻と番号。
    #[save(3)]
    pub stamp: Option<Stamp>,
}

/// 他の名前もあるファイル `path` の中身の番号。
fn shared_node<N: Namespace + ?Sized>(path: &FoldedPath, storage: &mut N) -> Option<u64> {
    let found = storage.identify(&path.clone().into_path()).ok().flatten()?;
    (found.links > 1).then_some(found.node)
}

/// 開いているファイルの、保存を開いたホストで開き直すのに要るもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 保存した側のホストの識別。
    #[save(1)]
    pub token: u64,
    /// 道筋。
    #[save(2)]
    pub path: FoldedPath,
    /// 読むか。
    #[save(3)]
    pub read: bool,
    /// 書くか。
    #[save(4)]
    pub write: bool,
}

impl Files {
    /// ホストで開いている全てのファイル (ハンドルを閉じた後で、未完了の要求を待つものも)。
    pub fn all_held(&self) -> impl Iterator<Item = Held> {
        self.open.values().map(|file| Held { token: file.token.0, path: file.path.clone(), read: file.opening.reads_host(), write: file.opening.access.write })
    }

}
