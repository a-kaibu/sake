//! 例外の処理を通さずにプロセスを終える (kernel32 の `RaiseFailFastException`)。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_winapi::args::Flags;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::thread::leaving::{Departure, Leave, Turn, away};

/// 例外の記録を渡さないときの終了コード (STATUS_FAIL_FAST_EXCEPTION)。
const FAIL_FAST: u32 = 0xC000_0602;

sake_core::cases! {
    /// `RaiseFailFastException` の扱わない使い方。
    FailFastCase {
        UnreadableRecord = "読めない例外の記録を渡す RaiseFailFastException",
    }
}

/// `RaiseFailFastException(例外の記録, 文脈, 旗)`。
///
/// # 契約
/// - 拒む: NULL でない読めない記録は扱わない使い方
/// - 後: 例外の処理にもプロセスの終了の知らせにも渡さず、プロセスを終えて戻らない。終了コードは記録の例外コード、記録が NULL なら STATUS_FAIL_FAST_EXCEPTION @test(the_record_chooses_the_exit_code) @test(sake::guests miscq::the_default_host_matches_windows)
pub struct RaiseFailFast;

impl Leave for RaiseFailFast {
    type Args = (Va, Va, Flags);
    type State<'a> = Guest<'a>;

    fn leave(mut guest: Guest<'_>, (record, _, _): Self::Args) -> Result<Turn, Halt> {
        let code = if record.get() == 0 {
            FAIL_FAST
        } else {
            let [code] = guest.words::<1>(record).map_err(|_| Halt::Refused(FailFastCase::UnreadableRecord.into()))?;
            code
        };
        Ok(away(Departure::KillProcess(code)))
    }
}
