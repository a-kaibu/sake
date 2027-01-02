//! `guest/mac/zlib.m` と `guest/mac/iconv.m`・`iconvedges.m` を自前の libSystem で動かし、libz と libiconv の答えを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod codecs {
    use crate::record;

    /// `crc32`・`inflate` の欄の進み方と戻り値。
    #[test]
    fn zlib_gives_what_macos_gives() {
        record::matches_record("zlib", "codecs-zlib");
    }

    /// ASCII の `iconv` の欄の進み方と戻り値。
    #[test]
    fn iconv_gives_what_macos_gives() {
        record::matches_record("iconv", "codecs-iconv");
    }

    /// 合成の順と、誤りのある入力で読む数・書く数・`errno`。
    #[test]
    fn iconv_composes_and_fails_like_macos() {
        record::matches_record("iconvedges", "codecs-iconvedges");
    }
}
