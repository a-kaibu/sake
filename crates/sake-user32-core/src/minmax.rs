//! WM_GETMINMAXINFO の答えの範囲に大きさを収める。

#[cfg(test)]
mod tests;

use sake_geom::Rect;

/// MINMAXINFO の 40 バイトの追う大きさの範囲に収めた長方形 `rect`。
///
/// # 契約
/// - 拒む: 40 バイトでなければ `None`
/// - 後: 幅と高さを ptMaxTrackSize 以下、ptMinTrackSize 以上にした (左上は同じ) 長方形 @test(sizes_stay_in_the_track_range)
#[must_use]
pub fn track(rect: Rect<i32>, info: &[u8]) -> Option<Rect<i32>> {
    let words: [u8; 40] = info.try_into().ok()?;
    let word = |at: usize| words.as_chunks::<4>().0.get(at).map(|bytes| i32::from_le_bytes(*bytes));
    let (min_x, min_y, max_x, max_y) = (word(6)?, word(7)?, word(8)?, word(9)?);
    let (width, height) = (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top));
    let fit = |value: i32, min: i32, max: i32| value.min(max).max(min).max(0);
    Some(Rect { left: rect.left, top: rect.top, right: rect.left.saturating_add(fit(width, min_x, max_x)), bottom: rect.top.saturating_add(fit(height, min_y, max_y)) })
}
