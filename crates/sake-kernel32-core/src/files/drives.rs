//! ドライブの並びの計算。

#[cfg(kani)]
mod proofs;

/// 一つのドライブの根の長さ (`C:\` と終わりの 0) の文字の数。
const ROOT_LEN: u32 = 4;

/// GetLogicalDriveStrings の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strings {
    /// 入れ物へ書く根の数。
    pub written: u32,
    /// 返す長さ (文字の数)。
    pub returned: u32,
}

/// 機械の持つドライブの数。
#[derive(Clone, Copy, Debug)]
pub struct Drives(pub u32);

impl Drives {
    /// 根の並びを大きさ `size` の入れ物へ書く数と、返す値。
    ///
    /// # 契約
    /// - 後: 書く数は、後ろの終わりの 0 まで入る数 (ドライブの数まで)。返すのは、全て書けば終わりの 0 を除いた長さ、他は含めた長さ (溢れれば u32 の上限で止まる) @test(sake::guests drivestr::the_default_host_matches_windows) @kani(drive_strings_answers)
    #[must_use]
    pub const fn strings_in(self, size: u32) -> Strings {
        let fit = size.saturating_sub(1) / ROOT_LEN;
        let length = self.0.saturating_mul(ROOT_LEN);
        if fit < self.0 { Strings { written: fit, returned: length.saturating_add(1) } } else { Strings { written: self.0, returned: length } }
    }
}

/// ドライブの文字の並びのビット (A が 0)。
///
/// # 契約
/// - 後: 英大文字 `x` ごとに `x - 'A'` のビットを立てた和 (英大文字でなければ立てない) @kani(drive_masks) @test(sake::guests volinfo::the_default_host_matches_windows)
#[must_use]
pub const fn mask(mut letters: &[u8]) -> u32 {
    let mut mask = 0;
    while let Some((letter, rest)) = letters.split_first() {
        if letter.is_ascii_uppercase() {
            mask |= 1 << (*letter & 0x1F).saturating_sub(1);
        }
        letters = rest;
    }
    mask
}
