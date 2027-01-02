//! `guest/mac/accounts.m` を自前の libSystem で動かし、`faccessat`・`utimes` と名前の引き当てを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod accounts {
    use crate::record;

    /// 権限の確かめ、時刻の書き換え、利用者とグループの名前の引き当てと小さい入れ物。
    #[test]
    fn accounts_are_looked_up_as_on_macos() {
        record::matches_record("accounts", "accounts");
    }
}
