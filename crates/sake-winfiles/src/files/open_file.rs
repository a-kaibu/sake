//! 開いたファイル一つと、その保存の形。

use sake_host::{FileToken, FoldedPath};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::stamps::Pinned;

use super::{Access, Opening, SecurityRights, Share};

/// 開いているファイル。
#[derive(Clone, Debug, Save)]
#[save(through = SavedFile)]
pub struct OpenFile {
    pub(super) token: FileToken,
    pub(super) path: FoldedPath,
    pub(super) opening: Opening,
    pub(super) position: u64,
    /// ゲストがまだ閉じていないハンドルの数。
    pub(super) handles: u32,
    /// 終端していない要求の数。
    pub(super) in_flight: u32,
    /// このハンドルで書いて、まだ伝えていない変化。
    pub(super) unsent: Unsent,
    /// このハンドルで書いても動かさない時刻。
    pub(super) pinned: Pinned,
}

/// 保存に書く [`OpenFile`]。
#[derive(Save)]
pub(super) struct SavedFile {
    #[save(1)]
    pub(super) token: FileToken,
    #[save(2)]
    pub(super) path: FoldedPath,
    #[save(3)]
    pub(super) read: bool,
    #[save(4)]
    pub(super) write: bool,
    #[save(5)]
    pub(super) share: Share,
    #[save(6)]
    pub(super) position: u64,
    #[save(7)]
    pub(super) handles: u32,
    #[save(8)]
    pub(super) in_flight: u32,
    #[save(9)]
    pub(super) unsent: Unsent,
    #[save(10)]
    pub(super) pinned: Pinned,
    #[save(11, absent = false)]
    pub(super) delete: bool,
    /// 属性と時刻を変えられるか。この欄の無い保存を書いた版は、書けるファイルだけを変えられるものとして開いた。
    #[save(12, absent = None)]
    pub(super) attributes: Option<bool>,
    #[save(13, absent = false)]
    pub(super) vanishes: bool,
    /// 記述子に触れる権利。
    #[save(14, absent = None)]
    pub(super) security: Option<SecurityRights>,
}

impl From<&OpenFile> for SavedFile {
    fn from(file: &OpenFile) -> Self {
        let OpenFile { token, path, opening: Opening { access, share, vanishes }, position, handles, in_flight, unsent, pinned } = file.clone();
        let Access { read, write, delete, attributes, security } = access;
        SavedFile { token, path, read, write, share, position, handles, in_flight, unsent, pinned, delete, attributes: Some(attributes), vanishes, security: Some(security) }
    }
}

impl From<SavedFile> for OpenFile {
    fn from(saved: SavedFile) -> Self {
        let SavedFile { token, path, read, write, share, position, handles, in_flight, unsent, pinned, delete, attributes, vanishes, security } = saved;
        let security = security.absent(Absent::Omitted, SecurityRights::older(read || write));
        let access = Access { read, write, delete, attributes: attributes.absent(Absent::Omitted, write), security };
        OpenFile { token, path, opening: Opening { access, share, vanishes }, position, handles, in_flight, unsent, pinned }
    }
}

/// 開いたファイルに書いて、まだ伝えていない変化 (ゲストが閉じたときに伝える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Unsent {
    /// 書いていない。
    #[save(1)]
    Nothing,
    /// 書いたが伸ばしていない (閉じたとき ARCHIVE を足す。guest/fileattr.golden の open.write)。
    #[save(2)]
    Written,
    /// 書いてファイルを伸ばした (閉じたときに大きさの変化も伝える。guest/chgkinds.golden の close.written)。
    #[save(3)]
    Grown,
}

impl Unsent {
    /// `grew` (伸ばしたか) の書き込みの後の変化。
    ///
    /// # 契約
    /// - 後: 一度でも伸ばしていれば [`Unsent::Grown`]、他は [`Unsent::Written`] @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(Self, bool) -> Self)]
    pub(super) const fn after(self, grew: bool) -> Unsent {
        if grew || matches!(self, Unsent::Grown) { Unsent::Grown } else { Unsent::Written }
    }
}

impl OpenFile {
    /// ホストでの識別。
    ///
    /// # 契約
    /// - 後: 開いたときのホストでの識別 @test(open_files_follow_the_model)
    #[must_use]
    pub const fn token(&self) -> FileToken {
        self.token
    }

    /// 道筋。
    ///
    /// # 契約
    /// - 後: 開いたときの (移したなら移した後の) 道筋 @test(open_files_follow_the_model)
    #[must_use]
    pub const fn path(&self) -> &FoldedPath {
        &self.path
    }

    /// 記述子に触れる権利。
    #[must_use]
    pub const fn security_rights(&self) -> SecurityRights {
        self.opening.access.security
    }

    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読むために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn readable(&self) -> bool {
        self.opening.access.read
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書くために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn writable(&self) -> bool {
        self.opening.access.write
    }

    /// 属性と時刻を変えられるか。
    ///
    /// # 契約
    /// - 後: 属性と時刻を変えるために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn stampable(&self) -> bool {
        self.opening.access.attributes
    }

    /// 次に読み書きする位置。
    ///
    /// # 契約
    /// - 後: 次に読み書きする位置 @test(open_files_follow_the_model)
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// ゲストがまだ閉じていないか。
    ///
    /// # 契約
    /// - 後: 閉じていないハンドルが一つ以上あるか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn held(&self) -> bool {
        self.handles > 0
    }

    /// 終端していない要求があるか。
    ///
    /// # 契約
    /// - 後: 終端していない要求が一つ以上あるか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.in_flight > 0
    }

    /// 転送したバイト数だけ位置を進める。
    ///
    /// # 契約
    /// - 後: 位置が `by` だけ進む (u64 の上限で止まる) @test(advancing_saturates)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub const fn advance(&mut self, by: u64) {
        self.position = self.position.saturating_add(by);
    }
}
