//! 他の DLL の子のウィンドウが非クライアントを塗る (comctl32 のツールバーの仕切り線)。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::look::Op;
use sake_gdi32::surface::{Area, Rgb};
use sake_geom::Point;

use super::{needs, outline, paint};
use crate::{Hwnd, User};

/// 子 `hwnd` の非クライアントのうち、ウィンドウの左上からの矩形 `fills` を塗ってホストへ見せる。
///
/// # 契約
/// - 拒む: [`needs::frame_dc`] の拒むものなら `End`
/// - 後: クライアントの外の `fills` が塗られる。最後のエラーは変えない @test(sake::guests toolbarshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 塗る途中の失敗
pub(crate) fn fill_outside(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, fills: &[(sake_geom::Rect<i32>, Rgb)]) -> Result<(), End> {
    let whole = outline(ctx.dll(), hwnd)?;
    let origin = Point { x: whole.left, y: whole.top };
    let ops: Vec<Op> = fills.iter().map(|&(rect, color)| {
        let area = Area { left: i64::from(rect.left), top: i64::from(rect.top), right: i64::from(rect.right), bottom: i64::from(rect.bottom) };
        Op::Fill(area.shift(origin), color)
    }).collect();
    let dc = needs::frame_dc(ctx, hwnd, whole)?;
    needs::draw_look(ctx, dc, &ops)?;
    needs::discard_dc(ctx, dc);
    paint::present(ctx, hwnd);
    Ok(())
}
