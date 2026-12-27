//! `pathconf` の答え。macOS の APFS のディレクトリと通常のファイル、devfs の `/dev/null` で確かめた値。

/// 名前の指すものが置かれている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volume {
    /// ディスク (APFS) のディレクトリか通常のファイル。
    Disk,
    /// `/dev/null`。
    Null,
}

/// `volume` の項目 `name` (`_PC_*`) の値。無い項目は `None` (EINVAL)。
///
/// # 契約
/// - 後: macOS の値 @test(known_names_have_one_value)
#[must_use]
pub const fn value(volume: Volume, name: i32) -> Option<u32> {
    match volume {
        Volume::Disk => disk(name),
        Volume::Null => null(name),
    }
}

/// APFS の値。
const fn disk(name: i32) -> Option<u32> {
    match name {
        1 => Some(32767),
        4 | 10 | 24 => Some(255),
        5 => Some(1024),
        6 => Some(512),
        7 | 8 => Some(200_112),
        11 | 14 | 19 | 25 => Some(0),
        12 | 13 | 15..=17 => Some(1),
        18 | 26 => Some(56),
        20 | 22 | 23 | 27 => Some(4096),
        21 => Some(65536),
        _ => None,
    }
}

/// devfs の `/dev/null` の値。
const fn null(name: i32) -> Option<u32> {
    match name {
        1 => Some(32767),
        2 | 3 => Some(1024),
        6 => Some(512),
        7 => Some(200_112),
        9 | 24 => Some(255),
        13 | 14 | 19 | 25 => Some(0),
        15..=17 => Some(1),
        20 | 22 | 23 => Some(4096),
        21 => Some(65536),
        26 => Some(31),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
