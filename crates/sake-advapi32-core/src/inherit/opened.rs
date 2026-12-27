//! ファイルを開くときに求める権利。

use super::FILES;

/// FILE_LIST_DIRECTORY (フォルダー)。子の属性を読める。
pub const LIST: u32 = 0x1;
/// FILE_ADD_FILE (フォルダー)。
pub const ADD_FILE: u32 = 0x2;
/// FILE_ADD_SUBDIRECTORY (フォルダー)。
pub const ADD_FOLDER: u32 = 0x4;
/// FILE_DELETE_CHILD (フォルダー)。子を消せる。
pub const DELETE_CHILD: u32 = 0x40;
/// DELETE。
pub const DELETE: u32 = 0x1_0000;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const SYNCHRONIZE: u32 = 0x10_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// CreateFile に渡した権利と開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 求めた権利。
    pub desired: u32,
    /// 閉じると消える。
    pub vanishes: bool,
    /// 中身を切り詰める。
    pub truncates: bool,
}

/// フォルダーの DACL が、中のファイルを開く者に与えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Above {
    /// 一覧できる。
    pub lists: bool,
    /// 中のものを消せる。
    pub deletes: bool,
}

impl Opened {
    /// 有るファイルの DACL に求める権利。
    ///
    /// # 契約
    /// - 後: 閉じると消えるなら DELETE、切り詰めるなら GENERIC_WRITE も求める。CreateFile はいつも SYNCHRONIZE と属性を読む権利を
    ///   足す。属性を読む権利は親を一覧でき、消す権利は親が子を消せれば持つ (guest/namedsec.golden の empty.*・read.*)
    #[must_use]
    pub const fn wanted(self, Above { lists, deletes }: Above) -> u32 {
        let asked = self.desired | if self.vanishes { DELETE } else { 0 } | if self.truncates { GENERIC_WRITE } else { 0 };
        let mut wanted = FILES.map(asked) | SYNCHRONIZE | FILE_READ_ATTRIBUTES;
        if lists {
            wanted &= !FILE_READ_ATTRIBUTES;
        }
        if deletes {
            wanted &= !DELETE;
        }
        wanted
    }
}
