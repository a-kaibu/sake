//! `guest/mac/condition.m` を自前の libSystem で動かし、条件変数・rwlock・鍵と `pthread_atfork` を macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod condition {
    use crate::record;

    /// 一つのスレッドの待ち合わせと、`fork` の前後の関数の順。
    #[test]
    fn waiting_and_forking_answer_as_macos_does() {
        record::matches_record("condition", "condition");
    }
}
