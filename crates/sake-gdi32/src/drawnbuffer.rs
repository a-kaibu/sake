//! 画面へ一度に写すために描きためるメモリ DC (Common-Controls 6 の BUTTON の WM_PAINT。guest/wizpaint.ja-golden: 親と自分に渡す
//! DC の切り取りの箱はボタンの大きさで、測るときに GetObjectType は OBJ_MEMDC、WindowFromDC は NULL だった)。

use sake_gdi32_core::measures::pixel_count;
use sake_raster::geom::{Point, Size};
use super::device::BLACK;
use super::draw::bit_blt;
use super::surface::{Area, Region, Rgb};
use super::{Bitmap, Device, Format, Gdi, Hgdi, Object, Spare, Surface};
use sake::end::End;
use sake::win::args::{Coord, Extent, Hdc, RasterOp};
use sake::win::ctx::Ctx;
use sake::win::state;

/// 写す ROP (SRCCOPY)。
const COPY: u32 = 0x00CC_0020;

impl Gdi {
    /// 幅 `width`・高さ `height` の、全て黒の 32 ビットのビットマップを選んだメモリ DC。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: 作ったときの属性の、`width` × `height` のビットマップだけを描く先にするメモリ DC @test(buffers_leave_nothing_behind)
    /// - 失敗: 変えうる self.objects — ビットマップを登録した後で DC の番号が尽きる
    #[flux_rs::spec(fn(&mut Self, Size<u32>) -> Option<Hgdi>)]
    pub fn buffer(&mut self, size: Size<u32>) -> Option<Hgdi> {
        let Size { width, height } = size;
        let pixels = vec![BLACK; pixel_count(size)];
        let bitmap = self.insert(Object::Bitmap(Bitmap::Device(Device { width, height, format: Format::Screen, pixels, spare: Spare::Zero }), None))?;
        let dc = Gdi::new_dc(Surface::Bitmap(Gdi::default_bitmap()), None);
        let dc = self.insert(Object::Dc(dc))?;
        self.select_bitmap(dc, bitmap)?;
        Some(dc)
    }

    /// [`Gdi::buffer`] の DC `dc` とそのビットマップを消す。
    ///
    /// # 契約
    /// - 後: DC も選んでいたビットマップも無い @test(buffers_leave_nothing_behind)
    pub fn discard_buffer(&mut self, dc: Hgdi) {
        let bitmap = self.dc_ref(dc).and_then(super::DcState::bitmap);
        self.remove(dc);
        if let Some(bitmap) = bitmap && !self.is_stock(bitmap) {
            self.remove(bitmap);
        }
    }

    /// DC `dc` のビューポートの原点を `at` にする。
    ///
    /// # 契約
    /// - 後: DC があれば原点が `at` @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, Point<i32>))]
    pub fn move_origin(&mut self, dc: Hgdi, at: Point<i32>) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.remap(|map| map.set_origin(sake_raster::gdi::map::Side::Viewport, at));
        }
    }

    /// [`Gdi::buffer`] の DC `dc` の切り取りを、`size` の全体から装置の座標の長方形 `hole` を抜いたものにする。
    ///
    /// # 契約
    /// - 後: DC があれば、切り取りが全体から `hole` を抜いた領域 @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi, Size<u32>, Area))]
    pub fn hollow(&mut self, dc: Hgdi, Size { width, height }: Size<u32>, hole: Area) {
        if let Some(state) = self.dc_state_mut(dc) {
            state.clip = Some(Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) })).without(hole).into());
        }
    }

    /// [`Gdi::buffer`] の DC `dc` の画素が全て `color` か。
    ///
    /// # 契約
    /// - 後: DC の選ぶ装置のビットマップの画素が全て `color` なら真。DC でないか他のビットマップなら偽 @test(buffers_leave_nothing_behind)
    #[must_use]
    pub fn plain(&self, dc: Hgdi, color: Rgb) -> bool {
        let bitmap = self.dc_ref(dc).and_then(super::DcState::bitmap).and_then(|bitmap| self.bitmap(bitmap));
        matches!(bitmap, Some(Bitmap::Device(device)) if device.pixels.iter().all(|pixel| *pixel == color))
    }
}

/// [`Gdi::buffer`] の DC `from` の左上から `width` × `height` を、DC `to` の左上へ写す。
///
/// # 契約
/// - 拒む: [`bit_blt`] の拒むもの
/// - 後: `to` の切り抜きの中が `from` の画素 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Hgdi, Hgdi, Size<u32>) -> Result<(), End>)]
pub fn show_buffer(ctx: &mut Ctx<'_, '_, Gdi>, to: Hgdi, from: Hgdi, Size { width, height }: Size<u32>) -> Result<(), End> {
    let reply = bit_blt(ctx, (Hdc(to.0), Coord(0), Coord(0), Extent(width.cast_signed()), Extent(height.cast_signed()), Hdc(from.0), Coord(0), Coord(0), RasterOp(COPY)))?;
    if matches!(reply, sake::win::Reply::Return(sake::win::api::TRUE)) { Ok(()) } else { Err(state("描きためた画素を写せない")) }
}

#[cfg(test)]
mod tests {
    use super::{BLACK, Gdi, Rgb, Size};

    /// 描きためる DC は黒で始まり、消せばビットマップも残らない。
    #[test]
    fn buffers_leave_nothing_behind() {
        let mut gdi = Gdi::default();
        let before = gdi.objects.len();
        let dc = gdi.buffer(Size { width: 3, height: 2 }).expect("DC");
        assert_eq!(gdi.objects.len(), before + 2);
        assert!(gdi.plain(dc, BLACK));
        assert!(!gdi.plain(dc, Rgb { red: 1, green: 0, blue: 0 }));
        gdi.discard_buffer(dc);
        assert_eq!(gdi.objects.len(), before);
        assert!(!gdi.plain(dc, BLACK));
    }
}
