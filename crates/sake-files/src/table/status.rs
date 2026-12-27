//! 開き方の権利と状態の旗。

/// 開いた向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読むだけ。
    Read,
    /// 書くだけ。
    Write,
    /// 読み書き。
    ReadWrite,
    /// 名前の指す所だけ (`O_PATH`)。内容にも属性にも触れられない。
    Path,
}

impl Access {
    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読めれば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn reads(self) -> bool {
        matches!(self, Access::Read | Access::ReadWrite)
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書ければ真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Access::Write | Access::ReadWrite)
    }
}

/// 開いた後でも変えられる状態の旗の集まり。ビットは OS の番号ではない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status(pub(super) u8);

impl Status {
    /// 旗が無い。
    pub const NONE: Status = Status(0);
    /// 待たない (`O_NONBLOCK`)。
    pub const NONBLOCK: Status = Status(1);
    /// 終わりへ書く (`O_APPEND`)。
    pub const APPEND: Status = Status(2);
    /// 用意ができれば知らせる (`O_ASYNC`)。
    pub const ASYNC: Status = Status(4);
    /// 書けば記憶まで届ける (`O_SYNC`)。
    pub const SYNC: Status = Status(8);
    /// 内容だけを記憶まで届ける (`O_DSYNC`)。
    pub const DATA_SYNC: Status = Status(16);

    /// 読んだ時刻を残さない (`O_NOATIME`)。
    pub const QUIET: Status = Status(32);

    /// OS の旗 `flags` のうち、対応 `table` にあるものの集まり。
    ///
    /// # 契約
    /// - 後: `flags` に立っている旗の全て @test(files_match_linux)
    #[must_use]
    pub fn from_bits(flags: u32, table: &[(u32, Status)]) -> Status {
        let mut all = Status::NONE;
        for (bit, one) in table {
            if flags & bit != 0 {
                all = all.with(*one);
            }
        }
        all
    }

    /// 両方の旗の集まり。
    ///
    /// # 契約
    /// - 後: どちらかにある旗の全て @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn with(self, other: Status) -> Status {
        Status(self.0 | other.0)
    }

    /// `other` の旗を除いた集まり。
    ///
    /// # 契約
    /// - 後: `other` に無い旗の全て @test(files_match_linux)
    #[must_use]
    pub const fn without(self, other: Status) -> Status {
        Status(self.0 & !other.0)
    }

    /// `other` の旗の全てを持つか。
    ///
    /// # 契約
    /// - 後: 全て持てば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn has(self, other: Status) -> bool {
        self.0 & other.0 == other.0
    }
}
