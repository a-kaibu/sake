//! 再生位置と通知の位置の計算。

use sake_num::Clamped;

#[cfg(test)]
mod tests;

/// 再生位置と通知の走査で同じ終端の規則を使う。
///
/// # 契約
/// - 後: ループは周回を除いた位置、それ以外は終端で停止。長さ 0 の位置は 0 @test(exhaustive_playback_cursors)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn position(size: u32, total: u64, looping: bool) -> u32 {
    let end = u64::from(size);
    let position = if looping { total.checked_rem(end).unwrap_or(0) } else { total.min(end) };
    u32::clamped(position)
}

/// 現在地は含めず、次に通知位置を踏むまでの距離。期限と通過判定に共通。
///
/// # 契約
/// - 前: offset は停止通知以外の有効な位置、from は終端以下 @caller
/// - 拒む: 周回せず既に通過した位置なら None
/// - 後: 同じ位置は一周後。全長と位置を先に足さず 32 ビットに収める @test(exhaustive_notification_ranges)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub const fn distance(size: u32, from: u32, offset: u32, looping: bool) -> Option<u32> {
    let start = if looping && from == size { 0 } else { from };
    if offset > start {
        Some(offset.saturating_sub(start))
    } else if looping {
        Some(size.saturating_sub(start).saturating_add(offset))
    } else {
        None
    }
}

/// 時計なら周回数を保つ。位置の指定なら、過去の周回数を捨てて移動の両端を同じ周に置く。
///
/// # 契約
/// - 後: (走査の起点、更新後の累計、前進距離)。後ろへ戻すときの前進距離は 0 @test(exhaustive_notification_ranges)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn travel(cursor: u32, total: u64, advanced: u64, seek: Option<(u32, u32)>) -> (u32, u64, u64) {
    match seek {
        Some((from, to)) => (from, u64::from(to), u64::from(to.saturating_sub(from))),
        None => (cursor, total.saturating_add(advanced), advanced),
    }
}
