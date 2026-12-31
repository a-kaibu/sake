//! 関数の途中で呼んだ手続きの戻り。

use sake_save::Save;

use super::wait::alerted;
use super::{Arrived, At, Env, Loans, Reply, Resume, Windows};
use crate::end::End;

/// 関数の途中で呼んだ、ゲストの手続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Called {
    /// 関数の頼んだ手続き。戻りが頼みの答えになる。
    Asked(Resume),
    /// 警告可能な待ちに積まれた手続き。全て呼ぶと待ちが解ける。
    Alerts(Resume),
}

impl Called {
    /// 手続きが戻った後へ進む。
    pub(in crate::win) fn returned(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
        match self {
            Self::Asked(resume) => resume.run(loans, process, at, Arrived::Returned(result, contents)),
            Self::Alerts(resume) => alerted(loans, process, at, resume),
        }
    }

    /// 手続きが 32 ビットに収まらない答え `long` で戻った後へ進む。
    pub(in crate::win) fn returned_long(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, (long, contents): (u64, &[Vec<u8>])) -> Result<Reply, End> {
        match self {
            Self::Asked(resume) => resume.run(loans, process, at, Arrived::Long(long, contents)),
            Self::Alerts(resume) => alerted(loans, process, at, resume),
        }
    }
}

/// 葉の DLL が待っていた読み込みの続きを、値 0 と中身 `blocks` で進める。
///
/// # Errors
///
/// 続きを持たない関数か、続きの処理が止まる。
pub fn arrived(resume: Resume, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, blocks: &[Vec<u8>]) -> Result<Reply, End> {
    resume.run(loans, process, at, Arrived::Returned(0, blocks))
}

impl Resume {
    /// この続きの関数の名前。扱わない場合の知らせに使う。
    #[must_use]
    pub const fn api(&self) -> &'static str {
        self.api.name
    }
}
