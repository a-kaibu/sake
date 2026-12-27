//! ファイルの開き方: 求めるアクセスと、同じファイルを他が開くときに許すアクセスと、開けない訳。
//!
//! 共有の条件は、中身か名前に触れるアクセス (読む・書く・消す) を求める開き方どうしだけで比べる。属性と時刻だけを扱う開き方は、
//! 誰とも衝突しない (guest/filerights.golden)。

use sake_save::Save;

/// 開いたファイルに求めるアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// 中身を読む。
    pub read: bool,
    /// 中身を書く。
    pub write: bool,
    /// 消すか名前を変える。
    pub delete: bool,
    /// 属性と時刻を変える。
    pub attributes: bool,
    /// 記述子に触れる権利 (共有の条件は比べない)。
    pub security: SecurityRights,
}

/// ハンドルで記述子を読み書きする権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SecurityRights {
    /// READ_CONTROL: 記述子を読む。
    #[save(1)]
    pub read_control: bool,
    /// WRITE_DAC: DACL を書く。
    #[save(2)]
    pub write_dac: bool,
    /// WRITE_OWNER: 所有者と組を書く。
    #[save(3)]
    pub write_owner: bool,
}

impl SecurityRights {
    /// どれも無い。
    pub const NONE: Self = Self { read_control: false, write_dac: false, write_owner: false };

    /// この欄の無い保存を書いた版で開いたもの。その版は記述子を書く権利を求める開き方を扱わず、読み書きする開き方
    /// (GENERIC_READ・GENERIC_WRITE) は READ_CONTROL を持つ。
    #[must_use]
    pub const fn older(reads_or_writes: bool) -> Self {
        Self { read_control: reads_or_writes, write_dac: false, write_owner: false }
    }
}

impl Access {
    /// 中身を読むだけ。
    pub const READ: Self = Self { read: true, write: false, delete: false, attributes: false, security: SecurityRights::NONE };
    /// 中身を書くだけ。
    pub const WRITE: Self = Self { read: false, write: true, delete: false, attributes: true, security: SecurityRights::NONE };
    /// 消すだけ。
    pub const DELETE: Self = Self { read: false, write: false, delete: true, attributes: false, security: SecurityRights::NONE };

    /// 共有の条件を比べるアクセスか。
    ///
    /// # 契約
    /// - 後: 読むか書くか消すなら真 @kani(share_rules)
    #[must_use]
    const fn checked(self) -> bool {
        self.read || self.write || self.delete
    }

    /// `share` がこのアクセスを許すか。
    ///
    /// # 契約
    /// - 後: 読むなら読むことを、書くなら書くことを、消すなら消すことを `share` が許す @kani(share_rules)
    #[must_use]
    const fn allowed_by(self, share: Share) -> bool {
        (!self.read || share.read) && (!self.write || share.write) && (!self.delete || share.delete)
    }
}

/// 同じファイルを他が開くときに許すアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Share {
    /// 読み出しを許す。
    #[save(1)]
    pub read: bool,
    /// 書き込みを許す。
    #[save(2)]
    pub write: bool,
    /// 消すことを許す (FILE_SHARE_DELETE)。
    #[save(3)]
    pub delete: bool,
}

impl Share {
    /// 全てを許す。
    pub const ALL: Self = Self { read: true, write: true, delete: true };
}

/// ファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 求めるアクセス。
    pub access: Access,
    /// 他に許すアクセス。
    pub share: Share,
    /// 最後のハンドルを閉じるとファイルが消えるか (FILE_FLAG_DELETE_ON_CLOSE)。
    pub vanishes: bool,
}

impl Opening {
    /// ホストのファイルを読むために開くか。中身に触れない開き方も、在ることをホストで保つために読むだけで開く。
    ///
    /// # 契約
    /// - 後: 読むか、書かなければ真 @kani(share_rules)
    #[must_use]
    pub const fn reads_host(self) -> bool {
        self.access.read || !self.access.write
    }

    /// 二つの開き方が同じファイルに並べないか。
    ///
    /// # 契約
    /// - 後: 両方が共有の条件を比べるアクセスを求め、どちらかのアクセスをもう一方の共有が許さなければ真 @kani(share_rules) @test(sake-winfiles::files open_files_follow_the_model)
    #[must_use]
    pub const fn clashes(self, other: Opening) -> bool {
        self.access.checked() && other.access.checked() && !(self.access.allowed_by(other.share) && other.access.allowed_by(self.share))
    }
}

/// ファイルを開けない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// 開いているものと共有の条件が衝突する。
    Sharing,
    /// 消えると決まり、残りのハンドルが閉じるのを待っている。
    Vanishing,
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
