//! 版の情報の問い合わせの大きさと文字の決まり。

/// 資源の長さ `len` の版の情報の入れ物の大きさ (写しと印と ANSI の写しの場所)。
///
/// # 契約
/// - 後: `len` の 2 倍 + 4 (len が 65535 以下ならあふれない) @kani(version_full_size)
#[must_use]
#[flux_rs::sig(fn(u32) -> u32{v: v >= 4})]
pub const fn full_size(len: u32) -> u32 {
    len.saturating_mul(2).saturating_add(4)
}

/// UTF-16 の道筋の一文字が ASCII ならそのバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の文字は `None`
/// - 後: 0x7F 以下の文字はその下位のバイト @kani(version_ascii_units)
#[must_use]
pub const fn ascii_unit(unit: u16) -> Option<u8> {
    let [low, high] = unit.to_le_bytes();
    if high == 0 && low.is_ascii() { Some(low) } else { None }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
