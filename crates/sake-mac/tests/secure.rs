//! `guest/mac/secure.m` を自前の libSystem で動かし、暗号の乱数を macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod secure {
    use crate::record;

    /// 乱数を置き、長さの外は変えず、0 と大きな長さも成る。
    #[test]
    fn random_bytes_are_given_as_on_macos() {
        record::matches_record("secure", "secure");
    }
}
