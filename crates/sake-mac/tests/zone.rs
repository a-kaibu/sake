//! `guest/mac/zone-string.m` を自前の libSystem で動かし、時間帯の名前を引く呼び出しを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod zone {
    use crate::record;

    /// 時間帯の名前の長さ、直接の番地の無いこと、UTF-8 の取り出しと小さい入れ物。
    #[test]
    fn the_zone_name_is_read_as_on_macos() {
        record::matches_record("zone-string", "zone");
    }
}
