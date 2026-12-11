//! 楕円の領域の走査。
//!
//! 1 から 40 の幅と高さは Windows 実機で測った行ごとの区間をそのまま使う。
//! それより大きい幅と高さは、測っていないので整数の楕円式による近似にする。

/// 測った区間。幅と高さの組ごとに、各行の左端と右端 (排他) を 1 バイトずつ、
/// 空の行は 0xff 0xff として hex にしたもの。幅が外側で高さが内側。
const MEASURED: &str = include_str!("elliptic40.hex");
/// 1 つの幅について、高さ 1 から 40 までの行の数の和。
const ROWS_PER_WIDTH: i64 = 780;

/// 1 行の区間。
pub(crate) type Row = (i64, i64);

/// hex の 1 桁。
///
/// # 契約
/// - 前: なし
/// - 後: 0 から f の値。十六進でなければ 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn hex_digit(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte.wrapping_sub(b'0'),
        b'a'..=b'f' => byte.wrapping_sub(b'a').wrapping_add(10),
        _ => 0,
    }
}

/// 測った表の 1 バイト。
///
/// # 契約
/// - 前: なし
/// - 後: `index` のバイト。表の外なら 0xff
/// - 変える: なし
/// - 失敗: 何も変えない
fn measured_byte(index: usize) -> u8 {
    let Some(at) = index.checked_mul(2) else { return 0xff };
    let bytes = MEASURED.as_bytes();
    let (Some(hi), Some(lo)) = (bytes.get(at), bytes.get(at.saturating_add(1))) else { return 0xff };
    hex_digit(*hi).wrapping_shl(4).wrapping_add(hex_digit(*lo))
}

/// 測った幅と高さの行。無い行は `None`。
///
/// # 契約
/// - 前: `width` と `height` は 1 から 40
/// - 拒む: なし
/// - 後: `row` の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn measured_row(width: i64, height: i64, row: i64) -> Option<Row> {
    if row < 0 || row >= height.saturating_sub(1) {
        return None;
    }
    let height_index = height.saturating_sub(1).saturating_mul(height.saturating_sub(2)) / 2;
    let index = width.saturating_sub(1).saturating_mul(ROWS_PER_WIDTH).saturating_add(height_index).saturating_add(row);
    let index = usize::try_from(index).ok()?;
    let left = measured_byte(index.saturating_mul(2));
    let right = measured_byte(index.saturating_mul(2).saturating_add(1));
    if left == 0xff {
        return None;
    }
    Some((i64::from(left), i64::from(right)))
}

/// 床への除算。
///
/// # 契約
/// - 前: `divisor > 0`
/// - 後: `value / divisor` を床へ丸めた値
/// - 変える: なし
/// - 失敗: 何も変えない
fn div_floor(value: i128, divisor: i128) -> i128 {
    let q = value.checked_div(divisor).unwrap_or(0);
    if value.checked_rem(divisor).unwrap_or(0) != 0 && (value < 0) != (divisor < 0) { q.saturating_sub(1) } else { q }
}

/// 天井への除算。
///
/// # 契約
/// - 前: `divisor > 0`
/// - 後: `value / divisor` を天井へ丸めた値
/// - 変える: なし
/// - 失敗: 何も変えない
fn div_ceil(value: i128, divisor: i128) -> i128 {
    div_floor(value.saturating_add(divisor).saturating_sub(1), divisor)
}

/// 測っていない大きさの 1 行を楕円式で近似する。
///
/// # 契約
/// - 前: `width > 0`, `height > 0`, `0 <= row < height - 1`
/// - 拒む: なし
/// - 後: 行の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn approximate_row(width: i64, height: i64, row: i64) -> Option<Row> {
    let a = i128::from(width.saturating_sub(1));
    let b = i128::from(height.saturating_sub(1));
    if a <= 0 || b <= 0 {
        return None;
    }
    let y2 = i128::from(row).saturating_mul(2).saturating_sub(i128::from(height.saturating_sub(2)));
    let yy = y2.saturating_mul(y2).saturating_mul(a).saturating_mul(a);
    let limit = a.saturating_mul(a).saturating_mul(b).saturating_mul(b);
    if yy > limit {
        return None;
    }
    let mut lo = 0i128;
    let mut hi = a.saturating_add(1);
    while lo < hi {
        let mid = lo.saturating_add(hi.saturating_sub(lo) / 2).saturating_add(1);
        if mid.saturating_mul(mid).saturating_mul(b).saturating_mul(b).saturating_add(yy) <= limit {
            lo = mid;
        } else {
            hi = mid.saturating_sub(1);
        }
    }
    if lo == 0 {
        return None;
    }
    let center = i128::from(width.saturating_sub(2));
    let left = div_ceil(center.saturating_sub(lo), 2).max(0).min(i128::from(width));
    let right = div_floor(center.saturating_add(lo), 2).saturating_add(1);
    let right = right.max(0).min(i128::from(width));
    if right <= left {
        return None;
    }
    Some((i64::try_from(left).unwrap_or(0), i64::try_from(right).unwrap_or(0)))
}

/// 幅と高さの楕円の領域の行。
///
/// # 契約
/// - 前: なし
/// - 後: 行ごとの `(y, 左端, 右端)`。1 から 40 の幅と高さは Windows 実機で測った区間、他は近似。幅か高さが 1 以下なら空
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn rows(width: i64, height: i64) -> Vec<(i64, i64, i64)> {
    if width <= 1 || height <= 1 {
        return Vec::new();
    }
    let measured = (1..=40).contains(&width) && (1..=40).contains(&height);
    let mut out = Vec::new();
    for row in 0..height.saturating_sub(1) {
        let span = if measured { measured_row(width, height, row) } else { approximate_row(width, height, row) };
        if let Some((left, right)) = span {
            out.push((row, left, right));
        }
    }
    out
}
