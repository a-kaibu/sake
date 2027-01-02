//! 連ねた要求 (`IOSQE_IO_LINK`・`IOSQE_IO_HARDLINK`): 失敗の判断と、受け付けの誤りがあった鎖の答え。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;

/// `IOSQE_IO_LINK`。
const LINK: u8 = 1 << 2;
/// `IOSQE_IO_HARDLINK`。
const HARD_LINK: u8 = 1 << 3;

/// 次の要求とのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linkage {
    /// 鎖はここで終わる。
    Last,
    /// 次は、これが成功したときだけ行う。
    Soft,
    /// 次は、これが失敗しても行う。
    Hard,
}

impl Linkage {
    /// 要求の旗 `flags` のつながり。
    ///
    /// # 契約
    /// - 後: `IOSQE_IO_HARDLINK` があれば `Hard`、無くて `IOSQE_IO_LINK` があれば `Soft` @test(sake-linux-core uring::tests::chaining::a_chain_breaks_as_linux_does)
    #[must_use]
    pub const fn of(flags: u8) -> Linkage {
        if flags & HARD_LINK != 0 {
            Linkage::Hard
        } else if flags & LINK != 0 {
            Linkage::Soft
        } else {
            Linkage::Last
        }
    }
}

/// 鎖の中の要求の、失敗とみなす答え (`req_set_fail`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// 負の答え。
    Success,
    /// 負の答えか、頼んだ長さと違う答え。
    Length(u64),
    /// statx: 失敗でも後ろを取り消さない。
    Never,
    /// fsync: 記述子が使えない (EBADF) ときだけ。同期できない種類の EINVAL は続ける。
    Sync,
    /// 時間切れ: 負の答え。時刻が来たことを成功にする指定なら ETIME は除く。
    Timeout {
        /// `IORING_TIMEOUT_ETIME_SUCCESS`。
        expiry_succeeds: bool,
    },
}

impl Expect {
    /// 答え `result` が失敗か。
    ///
    /// # 契約
    /// - 後: 鎖の後ろを取り消す答えなら真 @test(sake-linux-core uring::tests::chaining::a_chain_breaks_as_linux_does)
    #[must_use]
    pub fn fails(self, result: i32) -> bool {
        let is = |errno: Errno| result == errno.number().cast_signed().wrapping_neg();
        match self {
            Expect::Success => result < 0,
            Expect::Never => false,
            Expect::Length(wanted) => u64::try_from(result) != Ok(wanted),
            Expect::Sync => is(Errno::BadDescriptor),
            Expect::Timeout { expiry_succeeds } => result < 0 && !(expiry_succeeds && is(Errno::Expired)),
        }
    }
}

/// 受け付けに失敗した要求のある鎖の、要求ごとの答え。`refused` は要求ごとの受け付けの誤り (無ければ `None`)。
///
/// # 契約
/// - 後: 誤りのある要求はその誤り、他は ECANCELED @test(sake-linux-core uring::tests::chaining::a_chain_breaks_as_linux_does)
#[must_use]
pub fn broken(refused: &[Option<i32>]) -> Vec<i32> {
    let canceled = Errno::Canceled.number().cast_signed().wrapping_neg();
    refused.iter().map(|own| own.absent(Absent::Omitted, canceled)).collect()
}
