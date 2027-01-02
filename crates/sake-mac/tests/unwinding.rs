//! `guest/mac/unwind.m` を自前の libSystem で動かし、`_Unwind_*` の出すものを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod unwinding {
    use crate::record;

    /// 後始末と捕捉の着地、残るレジスタ、捕まえ手の無い投げ、枠をたどる順、例外の消去。
    #[test]
    fn exceptions_unwind_as_on_macos() {
        record::matches_record("unwind", "unwinding");
    }
}
