//! 文字コードの決まり。

/// 932 の先頭のバイトかどうか (`IsDBCSLeadByteEx`)。先頭のバイトは続いた二つの範囲なので、表を引かずに比べる
/// (範囲が表と同じことは、sake の build.rs が全てのバイトについてコンパイルのときに確かめさせる)。
///
/// # 契約
/// - 後: 実機の IsDBCSLeadByteEx(932, byte) と同じ @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くか写すだけ)
#[must_use]
pub const fn is_lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// UTF-16 の一文字を 932 にした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// 1 バイト。
    One(u8),
    /// 2 バイト。
    Two(u8, u8),
    /// 変換できず、既定の文字に置き換える。
    Default,
}

pub mod oem437;
pub mod utf8;
pub mod western;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
