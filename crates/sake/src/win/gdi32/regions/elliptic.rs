//! 楕円と丸い角の矩形の領域の走査。
//!
//! 形は Ellipse・RoundRect の枠と同じ 3 次ベジェで、箱だけが [`Extent::Filled`] (guest/roundrgn.golden)。
//! 平坦化した折れ線を 28.4 固定小数点の走査で行ごとの区間にする。
use crate::end::End;
use crate::win::gdi32::arc::{self, Extent};
use crate::win::gdi32::draw::{ellipse_points_fixed, fixed_polygon_rows, flatten_polybezier};

/// 行の番号と、その行の `[左, 右)` の区間。
pub(crate) type Rows = Vec<(i64, Vec<(i64, i64)>)>;

/// 左上が原点の、幅と高さの楕円の領域の行。
///
/// # 契約
/// - 拒む: 平坦化器の届かない大きさなら `End`
/// - 後: 行ごとの区間。幅か高さが 0 なら空 @test(the_ellipses_match_windows_at_every_measured_size) @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 幅と高さはどの値でも (届かない大きさは断る)
#[flux_rs::spec(fn(&str, i64, i64) -> Result<Vec<(i64, Vec<(i64, i64)>)>, End>)]
pub(crate) fn rows(api: &'static str, width: i64, height: i64) -> Result<Rows, End> {
    let Some(points) = ellipse_points_fixed(Extent::Filled, [0, 0, width, height]) else {
        return Ok(Vec::new());
    };
    Ok(scanned(&flatten_polybezier(api, &points)?, 0, height))
}

/// 角の楕円の直径が `corner` の、丸い角の矩形 `[左, 上, 右, 下]` の領域の行。
///
/// # 契約
/// - 前: 左は右以下、上は下以下
/// - 拒む: 平坦化器の届かない大きさなら `End`
/// - 後: 行ごとの区間。直径のどちらかが 0 なら角の丸くない、右と下が一画素内側の矩形。幅が 0 なら左の外の一列 @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 座標と直径はどの値でも (届かない大きさは断る)
#[flux_rs::spec(fn(&str, [i64; 4], (i32, i32)) -> Result<Vec<(i64, Vec<(i64, i64)>)>, End>)]
pub(crate) fn rounded_rows(api: &'static str, area: [i64; 4], corner: (i32, i32)) -> Result<Rows, End> {
    let mut line = arc::roundrect_geometry(api, Extent::Filled, area, corner)?;
    if let Some(first) = line.first().copied() {
        line.push(first);
    }
    Ok(scanned(&line, area[1], area[3]))
}

/// 閉じた折れ線 `line` の、`top` の一つ上から `bottom` までの行。
///
/// # 契約
/// - 後: 行ごとの区間 ([`fixed_polygon_rows`] の値)
/// - 変える: なし
///
/// 篩型で絞らない: 行の範囲はどの値でも (無い行は書かない)
#[flux_rs::spec(fn(&[(i64, i64)], i64, i64) -> Vec<(i64, Vec<(i64, i64)>)>)]
fn scanned(line: &[(i64, i64)], top: i64, bottom: i64) -> Rows {
    fixed_polygon_rows(std::slice::from_ref(&line), false, top.saturating_sub(1)..bottom)
}

#[cfg(test)]
mod tests;
