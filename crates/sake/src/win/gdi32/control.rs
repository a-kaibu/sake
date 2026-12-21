//! user32 のコントロールの描画のために gdi32 がすること: システムの色のブラシ、コントロールの DC、画素ごとの絵。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use super::draw::{draw_target, paint};
use super::surface::{Area, Rgb, to_raw};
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

/// DC `dc` の論理の (0, 0) からの (`width`, `height`) の各画素を `pixel(x, y)` の色にする。
///
/// # 契約
/// - 拒む: 描けない面、32 ビットに収まらない位置、表せない色なら `End`
/// - 後: 面と切り抜きの中の (x, y) の画素が `pixel(x, y)`、他は前のまま @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを塗った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (面の外は切る)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, &str, Hgdi, (i32, i32), F) -> Result<(), End>)]
pub(crate) fn plot<F: Fn(i32, i32) -> Rgb>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, (width, height): (i32, i32), pixel: F) -> Result<(), End> {
    let target = draw_target(ctx, api, dc.0)?;
    let (left, top) = target.dc.device(0, 0);
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette().to_vec());
    for part in target.clip.intersect(Area::at(left, top, i64::from(width), i64::from(height))).areas() {
        paint(ctx, &target.pixels, *part, |px, py, _| {
            let local = |at: u32, origin: i64| i32::try_from(i64::from(at).wrapping_sub(origin)).map_err(|_| unsupported(api, Gdi32Case::TooWide));
            to_raw(pixel(local(px, left)?, local(py, top)?), depth, &palette).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))
        })?;
    }
    Ok(())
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
