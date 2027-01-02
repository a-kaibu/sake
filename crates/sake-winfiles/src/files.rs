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
mod pins;

mod open_file;

pub use sake_kernel32_core::handles::FileKey;
use sake_host::{FoldedPath, Namespace};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;
use sake_winapi::error::WinError;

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
    owner: FileKey,
    /// 掛けた範囲。
    span: Span,
    /// 掛け方。
    hold: Hold,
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
    open: BTreeMap<FileKey, OpenFile>,
    next: u32,
    /// 開いているファイルの長さ (道筋ごと)。開いたときのホストの長さから始め、書いた分だけ伸ばす。
    lengths: BTreeMap<Subject, u64>,
    /// ゲストが作るか変えた名前の属性 (sake の記憶域は属性を持たないので、実行の間だけ道筋ごとに覚える)。
    marks: BTreeMap<Subject, Marks>,
    /// 名前の時刻と番号 (同じく実行の間だけ覚える)。
    stamps: Stamps,
    /// 範囲の錠と、掛けたハンドル (掛けた順)。ゲストが閉じたハンドルの錠は無い。掛けるゲストは稀なので、開いたファイルごとの欄にしない。
    locks: Vec<Lock>,
    /// 消えると決まり、残りのハンドルが閉じるのを待つファイル。どれも閉じていないハンドルがある。
    vanishing: BTreeSet<FoldedPath>,
    /// 同じ中身を指す名前の組。
    linked: Linked,
    /// 組の名前ごとの、ディレクトリの一覧に出る情報。NTFS はこれを、その名前で触れたときにだけ更新する (guest/linkshare.golden の
    /// list closed・list opened)。
    listed: BTreeMap<FoldedPath, Listed>,
    /// 開いているディレクトリ。鍵はファイルと同じ番号の並び。
    directories: BTreeMap<FileKey, OpenDirectory>,
    /// ゲストが付けたか移した記述子。
    securities: Securities,
    /// ハンドルを閉じた後も残る共有の条件 ([`Files::pin`])。
    pins: BTreeMap<u32, (FoldedPath, bool)>,
    /// 像の写像 (SEC_IMAGE) が残るファイル。鍵は写像の番号 ([`Files::image`])。
    images: BTreeMap<u32, FoldedPath>,
}

/// 組の名前の、ディレクトリの一覧に出る情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 覚えていた属性。
    pub marks: Option<Marks>,
    /// 長さ。
    pub len: u64,
    /// 時刻と番号。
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
    pub token: u64,
    /// 道筋。
    pub path: FoldedPath,
    /// 読むか。
    pub read: bool,
    /// 書くか。
    pub write: bool,
}

impl Files {
    /// ホストで開いている全てのファイル (ハンドルを閉じた後で、未完了の要求を待つものも)。
    pub fn all_held(&self) -> impl Iterator<Item = Held> {
        self.open.values().map(|file| Held { token: file.token.0, path: file.path.clone(), read: file.opening.reads_host(), write: file.opening.access.write })
    }

}

/// 開けない訳 `obstacle` の最後のエラー。
///
/// # 契約
/// - 後: 共有の衝突は ERROR_SHARING_VIOLATION、消えるのを待つファイルは ERROR_ACCESS_DENIED @test(sake::guests closedel::the_default_host_matches_windows) @kani(create_file_obstacles)
#[must_use]
pub const fn obstacle_error(obstacle: Obstacle) -> WinError {
    match obstacle {
        Obstacle::Sharing => WinError::SHARING_VIOLATION,
        Obstacle::Vanishing => WinError::ACCESS_DENIED,
    }
}

#[cfg(kani)]
mod proofs;
