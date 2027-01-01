//! user32 のコントロールの描画のために gdi32 がすること: システムの色のブラシ、コントロールの DC の書体と色。

use sake_gdi32_core::measures::offset_from;
use crate::mapping::Mapped as _;
use sake_gdi32_core::dc::Value;
use sake_gdi32_core::state::ChosenFont;
use sake_raster::geom::{Point, Size};
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::state;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use super::draw::{draw_target, paint};
use super::colorref::ColorRef;
use super::surface::{Area, Depth, Rgb, from_raw, to_raw};
use sake_gdi32_core::brushing::Tile;
use super::{Brush, Gdi, Hgdi, Object, system_brush_handle};

/// ScrollBar の溝のブラシのハンドルの番号 (システムの色の番号はここより小さい)。
const TRACK: u8 = 127;

impl Gdi {
    /// システムの色の番号 `index` (色 `color`) のブラシ。何度尋ねても同じハンドルで、標準のオブジェクトと同じく DeleteObject で
    /// 消えない (Windows 実機 guest/ctlpaint.golden の default)。
    ///
    /// # 契約
    /// - 後: 番号 `index` のハンドルに `color` の単色のブラシがある @kani(gdi_system_brush_handles) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(system_brushes_are_kept)
    #[flux_rs::spec(fn(&mut Self, u8, Rgb) -> Hgdi)]
    pub fn system_brush(&mut self, index: u8, color: Rgb) -> Hgdi {
        let handle = system_brush_handle(index);
        self.objects.entry(handle).or_insert(Object::Brush(Brush::Solid(ColorRef::of(color))));
        handle
    }

    /// ScrollBar の溝を塗る、DC の背景の色と文字の色が交互に並ぶ 2×2 の模様のブラシ。何度尋ねても同じハンドルで、
    /// DeleteObject で消えない (Windows 実機 guest/scrollctl.golden の track)。
    ///
    /// # 契約
    /// - 後: いつも同じハンドルに上の模様のブラシがある @test(sake::guests scrollctl::the_default_host_matches_windows)
    pub fn track_brush(&mut self) -> Hgdi {
        let handle = system_brush_handle(TRACK);
        self.objects.entry(handle).or_insert(Object::Brush(Brush::Tile(handle)));
        self.tiles.entry(handle).or_insert_with(Tile::checker);
        handle
    }

    /// DC `dc` にフォント `font` を選ぶ (0 は選ばず、作ったときのシステムのフォントのまま)。
    ///
    /// # 契約
    /// - 後: DC があり `font` が 0 でなければ、選んでいるフォントが `font` @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, u32))]
    pub fn control_font(&mut self, dc: Hgdi, font: u32) {
        if font != 0 && let Some(state) = self.dc_state_mut(dc) {
            state.font = state.font.chosen(Hgdi(font));
        }
    }

    /// DC `dc` にフォント `font` を選び、前に選んでいたフォントを返す ([`Gdi::restore_font`] で戻す)。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: 選んでいるフォントが `font` で、答えは前のもの @test(sake::guests tabpaint::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, u32) -> Option<ChosenFont>)]
    pub fn lend_font(&mut self, dc: Hgdi, font: u32) -> Option<ChosenFont> {
        let state = self.dc_state_mut(dc)?;
        let before = state.font;
        state.font = before.chosen(Hgdi(font));
        Some(before)
    }

    /// [`Gdi::lend_font`] の返したフォントを DC `dc` に戻す。
    ///
    /// # 契約
    /// - 後: DC があれば、選んでいるフォントが `before` @test(sake::guests tabpaint::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, ChosenFont))]
    pub fn restore_font(&mut self, dc: Hgdi, before: ChosenFont) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.font = before;
        }
    }

    /// DC `dc` の文字の色と背景の色 (COLORREF)。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: 文字の色と背景の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub fn control_colors(&self, dc: Hgdi) -> Option<(ColorRef, ColorRef)> {
        self.dc_ref(dc).map(|state| (state.attributes.text(), state.attributes.background()))
    }

    /// 左上を基準に描く DC `dc` の、文字の色と、背景を塗る (OPAQUE) ならその色。
    ///
    /// # 契約
    /// - 拒む: DC でないか、TA_* の印のある DC、番号の色は `None`
    /// - 後: 文字の色と背景の色 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<(super::surface::Rgb, Option<super::surface::Rgb>)>)]
    #[must_use]
    pub fn text_colors(&self, dc: Hgdi) -> Option<(super::surface::Rgb, Option<super::surface::Rgb>)> {
        let attributes = &self.dc_ref(dc)?.attributes;
        let text = attributes.text().plain().filter(|_| attributes.align() == 0)?;
        let back = if attributes.mode() == super::OPAQUE { Some(attributes.background().plain()?) } else { None };
        Some((text, back))
    }

    /// DC `dc` が文字の背景を塗る (OPAQUE) かと、TA_* の印。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: DC の今の属性 @test(sake::guests tabtext::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<(bool, u32)>)]
    #[must_use]
    pub fn text_mode(&self, dc: Hgdi) -> Option<(bool, u32)> {
        let attributes = &self.dc_ref(dc)?.attributes;
        Some((attributes.mode() == super::OPAQUE, attributes.align()))
    }

    /// DC `dc` の TA_* の印を `align` にする。
    ///
    /// # 契約
    /// - 後: DC があれば TA_* の印が `align` @test(sake::guests tabtext::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, u32))]
    pub fn set_text_mode(&mut self, dc: Hgdi, align: u32) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.attributes.replace(Value::Align, align);
        }
    }

    /// DC `dc` が文字の背景を塗らないようにする。
    ///
    /// # 契約
    /// - 後: DC があれば背景の塗り方が TRANSPARENT @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi))]
    pub fn leave_background(&mut self, dc: Hgdi) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.attributes.replace(Value::Mode, super::TRANSPARENT);
        }
    }

    /// DC `dc` の文字の色と背景の色を替える (COLORREF)。
    ///
    /// # 契約
    /// - 後: DC があれば文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, ColorRef, ColorRef))]
    pub fn set_control_colors(&mut self, dc: Hgdi, text: ColorRef, background: ColorRef) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.attributes.replace(Value::Text, text.word());
            state.attributes.replace(Value::Background, background.word());
        }
    }
}

/// DC `dc` の論理の左上から幅と高さの長方形の画素を、その中の位置と今の色から `pixel` の決める色に替える (DrawIconEx)。
///
/// # 契約
/// - 拒む: 描けない面、色の番号の面 (近い色への丸めを Windows で測っていない)、`pixel` が `None` を返す位置なら `End`
/// - 後: 面と切り抜きの中の長方形の画素が `pixel` の色、外は前のまま @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを塗った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, (Point<i32>, Size<u32>), F) -> Result<(), End>)]
pub fn merge<F: FnMut((u32, u32), Rgb) -> Option<Rgb>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, (Point { x, y }, Size { width, height }): (Point<i32>, Size<u32>), mut pixel: F) -> Result<(), End> {
    let target = draw_target(ctx, api, dc.0)?;
    let Point { x: left, y: top } = target.dc.shift(api)?.point(x, y);
    let depth = target.pixels.layout().depth();
    if !matches!(depth, Depth::Rgb24 | Depth::Rgb32) {
        return Err(unsupported(api, Gdi32Case::IconOnIndexedSurface));
    }
    for part in target.clip.intersect(Area::at(Point { x: left, y: top }, Size { width: i64::from(width), height: i64::from(height) })).areas() {
        paint(ctx, &target.pixels, *part, |px, py, old| {
            let place = offset_from(Point { x: px, y: py }, Point { x: left, y: top });
            let color = place.zip(from_raw(old, depth, &[])).and_then(|(place, old)| pixel(place, old));
            color.and_then(|color| to_raw(color, depth, &[])).ok_or(state("長方形の中の画素に色が無い"))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Brush, ColorRef, Gdi, Rgb};
    use crate::Object;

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
