//! 版の情報の問い合わせの大きさと文字の決まり。

/// 何も書かずに失敗すると Windows で測った入れ物の大きさ (GetFileVersionInfoA、guest/krkrpaths.golden の small)。
pub const MEASURED_SMALL: u32 = 64;

/// 資源の長さ `len` の版の情報の入れ物の大きさ (写しと印と ANSI の写しの場所)。
///
/// # 契約
/// - 後: `len` の 2 倍 + 4 (len が 65535 以下ならあふれない) @kani(version_full_size)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
#[flux_rs::sig(fn(u32) -> u32{v: v >= 4})]
pub const fn full_size(len: u32) -> u32 {
    len.saturating_mul(2).saturating_add(4)
}

/// 資源より小さい入れ物が、Windows で測った何も書かずに失敗する入れ物か (64 バイト以下の A 版の入れ物)。
///
/// # 契約
/// - 後: A 版で 64 バイト以下なら真 (guest/krkrpaths.golden の small)、他は偽 (縮め方を測っていないので止める) @kani(version_wide_answers)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
#[flux_rs::sig(fn(bool[@ansi], u32[@size]) -> bool[ansi && size <= 64])]
pub const fn measured_short(ansi: bool, size: u32) -> bool {
    ansi && size <= MEASURED_SMALL
}

/// UTF-16 の道筋の一文字が ASCII ならそのバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の文字は `None`
/// - 後: 0x7F 以下の文字はその下位のバイト @kani(version_wide_answers)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[must_use]
pub const fn ascii_unit(unit: u16) -> Option<u8> {
    let [low, high] = unit.to_le_bytes();
    if high == 0 && low.is_ascii() { Some(low) } else { None }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
