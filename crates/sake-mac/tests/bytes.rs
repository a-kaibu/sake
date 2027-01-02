//! `guest/mac/bytes.m` を自前の libSystem で動かし、大文字と小文字を除いた比べ方と丸めを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod bytes {
    use crate::record;

    /// `strcasecmp`・`__toupper`・`__strncpy_chk`・`floor`・`trunc` の答え。
    #[test]
    fn the_answers_are_the_ones_macos_gives() {
        record::matches_record("bytes", "bytes");
    }
}
