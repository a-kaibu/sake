//! ID3D11Device::CheckFeatureSupport の答えの表。

/// D3D11_FEATURE_D3D11_OPTIONS3 の後の、欄を足した大きさのある番号 (D3D11_FEATURE_D3D11_OPTIONS2)。
const OPTIONS2: u32 = 14;

/// 番号ごとの答えの語 (形を渡す 2 番と 3 番は語の数だけが合う)。語の数の 4 倍が、受ける大きさである。
static ANSWERS: [&[u32]; 21] = [
    &[1, 0],
    &[1],
    &[0, 0],
    &[0, 0],
    &[1],
    &[1; 14],
    &[0],
    &[1],
    &[3, 3],
    &[1],
    &[2, 1, 1, 1],
    &[1],
    &[1],
    &[1, 1, 1, 1],
    &[1, 1, 1, 3, 3, 1, 1, 1],
    &[1],
    &[0x1F, 0x1F],
    &[1],
    &[0],
    &[3],
    &[0, 3],
];

/// CheckFeatureSupport の問い。
#[derive(Clone, Copy, Debug)]
pub struct Question {
    /// D3D11_FEATURE の番号。
    pub feature: u32,
    /// 答えを受ける場所の大きさ。
    pub size: u32,
}

/// 問い `question` の答えの語。
///
/// # 契約
/// - 拒む: 無い番号か、合わない大きさは `None`
/// - 後: 番号の語。14 番は 0 の語を一つ足した大きさも受ける @test(sake::guests d3d11device::the_default_host_matches_windows) @kani(d3d11_feature_sizes)
///
/// 篩型で絞らない: 番号と大きさはどの値でも (表を引くだけ)
#[must_use]
pub fn answer(question: Question) -> Option<(&'static [u32], bool)> {
    let Question { feature, size } = question;
    let words = *ANSWERS.get(usize::try_from(feature).ok()?)?;
    let plain = u32::try_from(words.len()).ok()?.checked_mul(4)?;
    let longer = feature == OPTIONS2 && plain.checked_add(4) == Some(size);
    (size == plain || longer).then_some((words, longer))
}

#[cfg(test)]
mod tests;
