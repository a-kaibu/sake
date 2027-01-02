//! `guest/mac` の、ASCII でない名前を使うプログラムを動かし、APFS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod names {
    use crate::record;

    /// 使えない名前と長すぎる名前の、呼び出しごとの `errno`。
    #[test]
    fn unusable_and_long_names_fail_like_macos() {
        record::matches_record("filenames-errors", "names-errors");
    }

    /// ディレクトリを列挙する順と、返る綴り。
    #[test]
    fn a_directory_lists_names_like_macos() {
        record::matches_record("filenames-order", "names-order");
    }
}
