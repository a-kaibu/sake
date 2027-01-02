//! プロセスがジョブに入っているか (kernel32 の `IsProcessInJob`)。
//!
//! sake にはジョブ オブジェクトを作る関数が無いので、どのプロセスもジョブに入っていない。

#[cfg(test)]
mod tests;

use sake_winapi::args::Handle;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Processes, Right, chosen};
use crate::word::{FALSE, TRUE};

sake_core::cases! {
    /// `IsProcessInJob` の扱わない使い方。
    JobCase {
        JobHandle = "ジョブのハンドルを渡す IsProcessInJob",
    }
}

/// `IsProcessInJob(プロセス, ジョブ, 答えの置き場)`。
///
/// # 契約
/// - 拒む: ジョブが NULL でないこと。[`super::target`] の拒むハンドルは扱わない使い方。答えの置き場に書けなければ例外
/// - 後: 触れるプロセスなら置き場へ FALSE を書いて TRUE で、最後のエラーを変えない。他は [`super::target`] のエラーで FALSE @test(no_process_is_in_a_job) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn is_process_in_job(state: &mut dyn Processes, (process, job, result): (Handle, Handle, Va)) -> Result<Answer, Halt> {
    if job != Handle(0) {
        return Err(Halt::Refused(JobCase::JobHandle.into()));
    }
    if let Err(error) = chosen(state, process, Right::Limited)? {
        return Ok(Answer::fail(error, FALSE));
    }
    state.guest().write(result, &FALSE.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
