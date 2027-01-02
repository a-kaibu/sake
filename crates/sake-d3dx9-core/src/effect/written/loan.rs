//! 別の効果から書く間の、記録の状態の貸し借り。

use sake_save::Save;

use super::{Record, Values};

/// 別の効果から書く間、しまっておく記録の状態。
#[derive(Debug, Save)]
pub struct Loan {
    recording: bool,
    records: Vec<Record>,
}

impl Values {
    /// 別の効果から書く間、記録するかを呼んだ効果の `recording` にする。
    ///
    /// @test(effect::written::tests::a_loan_keeps_what_the_caller_would_record)
    #[must_use]
    pub fn lend(&mut self, recording: bool) -> Loan {
        Loan { recording: core::mem::replace(&mut self.recording, recording), records: core::mem::take(&mut self.records) }
    }

    /// [`Self::lend`] の前に戻し、その間に記録した呼び出しを返す。
    ///
    /// @test(effect::written::tests::a_loan_keeps_what_the_caller_would_record)
    pub fn give_back(&mut self, Loan { recording, records }: Loan) -> Vec<Record> {
        self.recording = recording;
        core::mem::replace(&mut self.records, records)
    }
}
