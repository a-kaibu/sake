//! 列の内側に入らない文字の省き方 (Windows 実機 guest/listellipsis.golden)。DrawText の DT_END_ELLIPSIS と同じで、入る一番長い
//! 初めの部分に "..." を続け、一字も入らなければ初めの一字に続ける。

#[cfg(test)]
mod tests;

/// 省いた所に続ける文字。
const DOTS: [u16; 3] = [46, 46, 46];

/// 幅 `room` に入らない文字 `units` を省いたもの。`width` は文字の幅を測る。
///
/// # 契約
/// - 拒む: `width` の拒むものは、そのまま
/// - 後: "..." を続けて `room` に入る一番長い初めの部分。一字も入らなければ初めの一字。代理の組は分けない @test(the_longest_start_that_fits_is_kept)
pub fn cut<E>(units: &[u16], room: i64, mut width: impl FnMut(&[u16]) -> Result<i64, E>) -> Result<Vec<u16>, E> {
    let first = if units.first().is_some_and(|&unit| high(unit)) { 2 } else { 1 };
    for keep in (first..=units.len()).rev() {
        let Some(start) = units.get(..keep) else { continue };
        if start.last().is_some_and(|&unit| high(unit)) {
            continue;
        }
        let mut shown = start.to_vec();
        shown.extend_from_slice(&DOTS);
        if width(&shown)? <= room {
            return Ok(shown);
        }
    }
    let mut shown = units.iter().take(first).copied().collect::<Vec<u16>>();
    shown.extend_from_slice(&DOTS);
    Ok(shown)
}

/// 代理の組の前の半分。
const fn high(unit: u16) -> bool {
    matches!(unit, 0xD800..=0xDBFF)
}
