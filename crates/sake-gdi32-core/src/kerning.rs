//! TrueType の詰め幅の表 (kern) の読み方。

#[cfg(kani)]
mod proofs;

/// 詰め幅の表 `table` に、詰める字の組があるか。
///
/// # 契約
/// - 拒む: 版 0 でない表と、途中で切れた表は `None`
/// - 後: 形 0 の最初の副表に組があれば真。形 0 の副表が無いか、最初のものが空なら偽 (向きの印は見ない) @kani(gdi_kerning_listed) @test(sake::guests fontlang::the_default_host_matches_windows)
#[must_use]
pub fn listed(table: &[u8]) -> Option<bool> {
    let word = |at: usize| table.get(at..).and_then(|rest| rest.first_chunk::<2>()).map(|bytes| u16::from_be_bytes(*bytes));
    if word(0)? != 0 {
        return None;
    }
    let mut at = 4usize;
    for _ in 0..word(2)? {
        let [_, format] = word(at.checked_add(4)?)?.to_le_bytes();
        if format == 0 {
            return Some(word(at.checked_add(6)?)? != 0);
        }
        at = at.checked_add(usize::from(word(at.checked_add(2)?)?))?;
    }
    Some(false)
}
