//! user32 のコントロールの描画のために gdi32 がすること: システムの色のブラシ、コントロールの DC の書体と色。

use super::colorref::ColorRef;
use super::surface::Rgb;
use super::{Brush, Gdi, Hgdi, Object, system_brush_handle};

impl Gdi {
    /// システムの色の番号 `index` (色 `color`) のブラシ。何度尋ねても同じハンドルで、標準のオブジェクトと同じく DeleteObject で
    /// 消えない (Windows 実機 guest/ctlpaint.golden の default)。
    ///
    /// # 契約
    /// - 後: 番号 `index` のハンドルに `color` の単色のブラシがある @kani(gdi_system_brush_handles) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(system_brushes_are_kept)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 番号はどの値でも (下位の 8 ビットを使う)
    #[flux_rs::spec(fn(&mut Self, u8, Rgb) -> Hgdi)]
    pub(crate) fn system_brush(&mut self, index: u8, color: Rgb) -> Hgdi {
        let handle = system_brush_handle(index);
        self.objects.entry(handle).or_insert(Object::Brush(Brush::Solid(ColorRef::of(color))));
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
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<(ColorRef, ColorRef)>)]
    pub(crate) fn control_colors(&self, dc: Hgdi) -> Option<(ColorRef, ColorRef)> {
        self.dc_ref(dc).map(|state| (state.attributes.text, state.attributes.background))
    }

    /// DC `dc` の文字の色と背景の色を替える (COLORREF)。
    ///
    /// # 契約
    /// - 後: DC があれば文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 色はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Hgdi, ColorRef, ColorRef))]
    pub(crate) fn set_control_colors(&mut self, dc: Hgdi, text: ColorRef, background: ColorRef) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.attributes.text = text;
            state.attributes.background = background;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Brush, ColorRef, Gdi, Rgb};
    use crate::win::gdi32::Object;

    /// システムの色のブラシは番号ごとに一つで、標準のオブジェクトとして残る。
    #[test]
    fn system_brushes_are_kept() {
        let mut gdi = Gdi::default();
        let color = Rgb { red: 240, green: 241, blue: 242 };
        let brush = gdi.system_brush(15, color);
        assert_eq!(gdi.system_brush(15, color), brush);
        assert_ne!(gdi.system_brush(5, color), brush);
        assert!(gdi.is_stock(brush));
        assert!(matches!(gdi.get(brush), Some(Object::Brush(Brush::Solid(kept))) if *kept == ColorRef::of(color)));
    }
}
