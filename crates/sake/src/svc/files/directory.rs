//! 開いたディレクトリ (FILE_FLAG_BACKUP_SEMANTICS を付けた CreateFile)。中身は読み書きできないので、ホストには
//! 何も開かず、道筋と、時刻を変えられるかと、ハンドルの数を覚える。

use sake_save::Save;

use sake_num::{Absent, OrAbsent as _};

use super::opening::{Access, Opening, SecurityRights, Share};
use crate::host::FoldedPath;

/// 開いているディレクトリ。
#[derive(Clone, Debug, Save)]
pub struct OpenDirectory {
    /// 道筋。
    #[save(1)]
    pub(super) path: FoldedPath,
    /// 中のものを一覧にする権利 (FILE_LIST_DIRECTORY) を求めたか。
    #[save(2)]
    read: bool,
    /// 中にファイルを足す権利 (FILE_ADD_FILE) を求めたか。
    #[save(3)]
    write: bool,
    /// 消すか名前を変える権利を求めたか。
    #[save(4)]
    delete: bool,
    /// 属性と時刻を変えられるか。
    #[save(5)]
    attributes: bool,
    /// 他に許すアクセス。
    #[save(6)]
    share: Share,
    /// ゲストがまだ閉じていないハンドルの数。
    #[save(7)]
    pub(super) handles: u32,
    /// 記述子に触れる権利。
    #[save(8, absent = None)]
    security: Option<SecurityRights>,
}

impl OpenDirectory {
    /// `opening` で開いた、ハンドル一つのディレクトリ `path`。
    ///
    /// # 契約
    /// - 後: ハンドルの数が 1 の、開き方の権利と共有を持つもの @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub(super) const fn new(path: FoldedPath, opening: Opening) -> OpenDirectory {
        let Access { read, write, delete, attributes, security } = opening.access;
        OpenDirectory { path, read, write, delete, attributes, share: opening.share, handles: 1, security: Some(security) }
    }

    /// 開き方 (共有の条件を比べるためのもの)。
    ///
    /// # 契約
    /// - 後: [`OpenDirectory::new`] に渡した権利と共有 @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn opening(&self) -> Opening {
        let access = Access { read: self.read, write: self.write, delete: self.delete, attributes: self.attributes, security: self.security() };
        Opening { access, share: self.share, vanishes: false }
    }

    /// 道筋。
    ///
    /// # 契約
    /// - 後: 開いた (移したなら移した後の) 道筋 @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub const fn path(&self) -> &FoldedPath {
        &self.path
    }

    /// 記述子に触れる権利。
    #[must_use]
    pub fn security(&self) -> SecurityRights {
        self.security.absent(Absent::Omitted, SecurityRights::older(self.read, self.write))
    }

    /// 属性と時刻を変えられるか。
    ///
    /// # 契約
    /// - 後: 属性と時刻を変えるために開いたか @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub const fn stampable(&self) -> bool {
        self.attributes
    }
}
