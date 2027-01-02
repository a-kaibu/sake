//! `guest/mac/vectors.m` を自前の libSystem で動かし、`readv`・`writev` の出すものを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod vectors {
    use crate::record;

    /// 番地の列の読み書き、断る数と記述子、触れられない番地を含む列の書き。
    #[test]
    fn vectors_are_read_and_written_as_on_macos() {
        record::matches_record("vectors", "vectors");
    }
}
