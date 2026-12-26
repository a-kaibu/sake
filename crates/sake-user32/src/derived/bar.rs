//! 受け継いだ欄の非クライアントの絵: 沈んだ縁と、スクロールの棒。
//!
//! 808 (Windows 11 の視覚の様式。guest/wizrich.ja-golden の picture viewer と guest/wizlines.ja-golden の picture narrow):
//! - 縁は外が COLOR_3DSHADOW と COLOR_3DHILIGHT、内が COLOR_3DDKSHADOW と COLOR_3DLIGHT。
//! - 棒は幅 17 で、左端の 1 列が COLOR_WINDOW、残りの 16 列が F0F0F0。上下の 17 行は矢印の場所で、指していない間は何も描かない。
//! - つまみは左端の列を 0 と数えて 8 と 9 の 2 列だけで、色は 858585、両端の行だけ 929292 と 939393。長さは、矢印の間の長さ × ページ / (最大 + 1) を
//!   四捨五入したもので、17 より短くならない。
//!
//! 複数行の入力欄の、動かせない縦と横の棒 (guest/wizmemo.ja-golden の picture memo) は、つまみが無く、端の矢印が灰色で現れる。クライアントに
//! 接する一列は COLOR_WINDOW で、二つの棒の間の角は全て F0F0F0。

use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_user32_core::bar::{faded_fills, track_fills};
pub(crate) use sake_user32_core::bar::Extent;
use super::super::control::look::sunken;
use super::super::syscolor::{Color, rgb};

/// 沈んだ縁の矩形 `whole` と、棒 `bar` があれば右の内側の棒の絵。
///
/// # 契約
/// - 拒む: [`thumb`] の拒むものは `None`
/// - 後: 縁の並びと、棒の地とつまみの並び @test(sake::wizard wizrich_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(Area, Option<Extent>) -> Option<Vec<Op>>)]
pub(super) fn frame(whole: Area, bar: Option<Extent>) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    let inside = sunken(&mut ops, whole);
    let Some(range) = bar else { return Some(ops) };
    ops.extend(track_fills(inside, range, rgb(Color::Window))?.into_iter().map(|(area, color)| Op::Fill(area, color)));
    Some(ops)
}

/// クライアントの矩形 `client` の右と下の、動かせない縦と横の棒の絵。
///
/// # 契約
/// - 後: 棒の地と、四つの灰色の矢印の並び @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(Area) -> Vec<Op>)]
pub(super) fn faded(client: Area) -> Vec<Op> {
    faded_fills(client, rgb(Color::Window)).into_iter().map(|(area, color)| Op::Fill(area, color)).collect()
}
