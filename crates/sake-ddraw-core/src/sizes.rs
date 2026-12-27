//! DirectDraw の呼び出しの大きさと参照の数: クリップの矩形の列、光の記述、参照の貸し借り。

/// Flip の後の並び: 各位置は `steps` 先の位置の値を受け取る。
///
/// # 契約
/// - 後: 長さは同じで、位置 i の値は元の i + `steps` (長さで折り返す) @test(sake_ddraw_core::sizes::tests::a_flip_turns_the_ring)
#[must_use]
pub fn turned<T: Copy>(ring: &[T], steps: usize) -> Vec<T> {
    ring.iter().copied().cycle().skip(steps).take(ring.len()).collect()
}

#[cfg(test)]
mod tests;

/// RGNDATAHEADER の大きさ。
const HEADER: u32 = 32;
/// 矩形一つの大きさ。
const RECT: u32 = 16;

/// `count` 個の矩形の RGNDATA の大きさ (RGNDATAHEADER と矩形の列)。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None` @test(sizes::tests::a_region_is_a_header_and_its_rects)
/// - 後: 32 と矩形ごとの 16 @test(sizes::tests::a_region_is_a_header_and_its_rects)
#[must_use]
pub const fn region(count: u32) -> Option<u32> {
    match count.checked_mul(RECT) {
        Some(rects) => rects.checked_add(HEADER),
        None => None,
    }
}

/// `count` 個の矩形の RGNDATA の頭の四つの語: 頭の大きさ、RDH_RECTANGLES、矩形の数、矩形の列の大きさ。
///
/// # 契約
/// - 拒む: 列の大きさが 32 ビットに収まらなければ `None` @test(sizes::tests::a_region_is_a_header_and_its_rects)
/// - 後: 上の四つの語 @test(sizes::tests::a_region_is_a_header_and_its_rects)
#[must_use]
pub const fn region_header(count: u32) -> Option<[u32; 4]> {
    match count.checked_mul(RECT) {
        Some(rects) => Some([HEADER, 1, count, rects]),
        None => None,
    }
}

/// 受け付ける二つの光の記述の語の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightWords {
    /// D3DLIGHT。
    pub first: usize,
    /// D3DLIGHT2。
    pub second: usize,
}

/// 光の記述の大きさ `size` が、D3DLIGHT か D3DLIGHT2 のものか。
///
/// # 契約
/// - 後: どちらかの語の数の 4 倍だけ真 @test(sizes::tests::a_light_is_one_of_two_sizes)
#[must_use]
pub fn light_of(size: u32, words: LightWords) -> bool {
    [words.first, words.second].iter().any(|words| usize::try_from(size) == Ok(words.saturating_mul(4)))
}

/// 参照の数 `refs` のオブジェクトを `count` 回渡した後の参照の数。
///
/// # 契約
/// - 拒む: 数があふれるなら `None` @kani(ddraw_lending_adds_the_references)
/// - 後: `count` 多い数 @kani(ddraw_lending_adds_the_references)
#[must_use]
pub const fn lent(refs: Refs, count: u32) -> Option<u32> {
    refs.0.checked_add(count)
}

/// 参照の数 `refs` のオブジェクトの参照を `count` 個手放した後の数。
///
/// # 契約
/// - 拒む: 持っている数より多ければ `None` @kani(ddraw_lending_adds_the_references)
/// - 後: `count` 少ない数 @kani(ddraw_lending_adds_the_references)
#[must_use]
pub const fn dropped(refs: Refs, count: u32) -> Option<u32> {
    refs.0.checked_sub(count)
}

/// オブジェクトの持つ参照の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refs(pub u32);
