//! 楕円の領域の走査。
//!
//! 1 から 40 の幅と高さは Windows 実機で測った行ごとの区間をそのまま使う。
//! それより大きい幅と高さは、測っていないので整数の楕円式による近似にする。
use crate::win::division::{ceil_div, floor_div};

/// 測った区間。幅と高さの組ごとに、各行の左端と右端 (排他) を 1 バイトずつ、空の行は 0xff 0xff。幅が外側で高さが内側。
/// ビルドが elliptic40.hex (十六進の文字) から作る。長さは 40 の幅 × 780 行 × 2 バイト。
static MEASURED: &[u8; 62_400] = include_bytes!(concat!(env!("OUT_DIR"), "/elliptic40.bin"));
/// 1 つの幅について、高さ 1 から 40 までの行の数の和。
const ROWS_PER_WIDTH: i64 = 780;

/// 1 行の区間。
pub(crate) type Row = (i64, i64);

/// 測った幅と高さの行。無い行は `None`。
///
/// # 契約
/// - 前: `width` と `height` は 1 から 40
/// - 拒む: なし
/// - 後: `row` の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64) -> Option<Row>)]
fn measured_row(width: i64, height: i64, row: i64) -> Option<Row> {
    if row < 0 || row >= height.saturating_sub(1) {
        return None;
    }
    let height_index = height.saturating_sub(1).saturating_mul(height.saturating_sub(2)) / 2;
    let index = width.saturating_sub(1).saturating_mul(ROWS_PER_WIDTH).saturating_add(height_index).saturating_add(row);
    let index = usize::try_from(index).ok()?;
    let (rows, _) = MEASURED.as_chunks::<2>();
    let [left, right] = *rows.get(index)?;
    if left == 0xff {
        return None;
    }
    Some((i64::from(left), i64::from(right)))
}



/// 測っていない大きさの 1 行を楕円式で近似する。
///
/// # 契約
/// - 前: `width > 0`, `height > 0`, `0 <= row < height - 1`
/// - 拒む: なし
/// - 後: 行の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64) -> Option<Row>)]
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
    let left = ceil_div(center.saturating_sub(lo), 2).max(0).min(i128::from(width));
    let right = floor_div(center.saturating_add(lo), 2).saturating_add(1);
    let right = right.max(0).min(i128::from(width));
    if right <= left {
        return None;
    }
    Some((i64::try_from(left).unwrap_or(0), i64::try_from(right).unwrap_or(0)))
}

/// 幅と高さの楕円の領域の行。
///
/// # 契約
/// - 後: 行ごとの `(y, 左端, 右端)`。1 から 40 の幅と高さは Windows 実機で測った区間、他は近似。幅か高さが 1 以下なら空
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(i64, i64) -> Vec<(i64, i64, i64)>)]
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
