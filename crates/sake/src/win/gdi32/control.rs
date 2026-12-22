//! user32 のコントロールの描画のために gdi32 がすること: システムの色のブラシ、コントロールの DC、画素ごとの絵。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::state;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use super::draw::{draw_target, paint};
use super::surface::{Area, Depth, Rgb, from_raw, to_raw};
use super::{Brush, Gdi, Hgdi, Object, SYSTEM_BRUSH_BASE};

impl Gdi {
    /// システムの色の番号 `index` (色 `color`) のブラシ。何度尋ねても同じハンドルで、標準のオブジェクトと同じく DeleteObject で
    /// 消えない (Windows 実機 guest/ctlpaint.golden の default)。
    ///
    /// # 契約
    /// - 後: 番号 `index` のハンドルに `color` の単色のブラシがある @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(system_brushes_are_kept)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 番号はどの値でも (下位の 8 ビットを使う)
    #[flux_rs::spec(fn(&mut Self, u8, Rgb) -> Hgdi)]
    pub(crate) fn system_brush(&mut self, index: u8, color: Rgb) -> Hgdi {
        let handle = Hgdi(SYSTEM_BRUSH_BASE.wrapping_add(u32::from(index).wrapping_mul(4)));
        self.objects.entry(handle).or_insert(Object::Brush(Brush::Solid(color)));
        handle
    }

    /// DC `dc` にフォント `font` を選ぶ (0 は選ばず、作ったときのシステムのフォントのまま)。
    ///
    /// # 契約
    /// - 後: DC があり `font` が 0 でなければ、選んでいるフォントが `font` @test(sake::guests ctlpaint::the_default_host_matches_windows)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hgdi, u32))]
    pub(crate) fn control_font(&mut self, dc: Hgdi, font: u32) {
        if font != 0 && let Some(state) = self.dc_state_mut(dc) {
            state.font = Hgdi(font);
        }
    }

    /// DC `dc` の文字の色と背景の色 (COLORREF)。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: 文字の色と背景の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<(u32, u32)>)]
    pub(crate) fn control_colors(&self, dc: Hgdi) -> Option<(u32, u32)> {
        self.dc_ref(dc).map(|state| (state.attributes.text, state.attributes.background))
    }

    /// DC `dc` の文字の色と背景の色を替える (COLORREF)。
    ///
    /// # 契約
    /// - 後: DC があれば文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 色はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Hgdi, u32, u32))]
    pub(crate) fn set_control_colors(&mut self, dc: Hgdi, text: u32, background: u32) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.attributes.text = text;
            state.attributes.background = background;
        }
    }
}

/// DC `dc` の論理の (0, 0) から、行ごとの色 `rows` の絵を置く。
///
/// # 契約
/// - 拒む: 描けない面、32 ビットに収まらない大きさ、表せない色なら `End`
/// - 後: 面と切り抜きの中の (x, y) の画素が `rows` の y 行目の x 番目の色、絵の外は前のまま @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを塗った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, &[Vec<Rgb>]) -> Result<(), End>)]
pub(crate) fn plot(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, rows: &[Vec<Rgb>]) -> Result<(), End> {
    let target = draw_target(ctx, api, dc.0)?;
    let (left, top) = target.dc.device(0, 0);
    let depth = target.pixels.layout().depth();
    let palette = target.pixels.palette().to_vec();
    let length = |count: usize| i64::try_from(count).map_err(|_| unsupported(api, Gdi32Case::TooWide));
    let (width, height) = (length(rows.first().map_or(0, Vec::len))?, length(rows.len())?);
    for part in target.clip.intersect(Area::at(left, top, width, height)).areas() {
        paint(ctx, &target.pixels, *part, |px, py, old| {
            let Some(color) = color_at(rows, i64::from(px).wrapping_sub(left), i64::from(py).wrapping_sub(top)) else { return Ok(old) };
            to_raw(color, depth, &palette).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))
        })?;
    }
    Ok(())
}

/// DC `dc` の論理の左上から幅と高さの長方形の画素を、その中の位置と今の色から `pixel` の決める色に替える (DrawIconEx)。
///
/// # 契約
/// - 拒む: 描けない面、色の番号の面 (近い色への丸めを Windows で測っていない)、`pixel` が `None` を返す位置なら `End`
/// - 後: 面と切り抜きの中の長方形の画素が `pixel` の色、外は前のまま @test(sake::guests seldir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを塗った後で止まる
///
/// 篩型で絞らない: 位置と大きさはどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, ((i32, i32), (u32, u32)), F) -> Result<(), End>)]
pub(crate) fn merge<F: FnMut((u32, u32), Rgb) -> Option<Rgb>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, ((x, y), (width, height)): ((i32, i32), (u32, u32)), mut pixel: F) -> Result<(), End> {
    let target = draw_target(ctx, api, dc.0)?;
    let (left, top) = target.dc.device(x, y);
    let depth = target.pixels.layout().depth();
    if !matches!(depth, Depth::Rgb24 | Depth::Rgb32) {
        return Err(unsupported(api, Gdi32Case::IconOnIndexedSurface));
    }
    for part in target.clip.intersect(Area::at(left, top, i64::from(width), i64::from(height))).areas() {
        paint(ctx, &target.pixels, *part, |px, py, old| {
            let inside = |at: u32, from: i64| u32::try_from(i64::from(at).wrapping_sub(from)).ok();
            let place = inside(px, left).zip(inside(py, top));
            let color = place.zip(from_raw(old, depth, &[])).and_then(|(place, old)| pixel(place, old));
            color.and_then(|color| to_raw(color, depth, &[])).ok_or(state("長方形の中の画素に色が無い"))
        })?;
    }
    Ok(())
}

/// 行ごとの色 `rows` の (`x`, `y`) の色。
///
/// # 契約
/// - 拒む: 絵の外なら `None`
/// - 後: y 行目の x 番目の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (外は `None`)
#[flux_rs::spec(fn(&[Vec<Rgb>], i64, i64) -> Option<Rgb>)]
fn color_at(rows: &[Vec<Rgb>], x: i64, y: i64) -> Option<Rgb> {
    let row = rows.get(usize::try_from(y).ok()?)?;
    row.get(usize::try_from(x).ok()?).copied()
}

#[cfg(test)]
mod tests {
    use super::{Brush, Gdi, Rgb};

    /// システムの色のブラシは番号ごとに一つで、標準のオブジェクトとして残る。
    #[test]
    fn system_brushes_are_kept() {
        let mut gdi = Gdi::default();
        let color = Rgb { red: 240, green: 241, blue: 242 };
        let brush = gdi.system_brush(15, color);
        assert_eq!(gdi.system_brush(15, color), brush);
        assert_ne!(gdi.system_brush(5, color), brush);
        assert!(gdi.is_stock(brush));
        assert_eq!(gdi.brush(brush), Some(Brush::Solid(color)));
    }
}
