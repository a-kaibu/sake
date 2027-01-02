//! 上の兄弟が覆う所: WS_CLIPSIBLINGS の子と、その様式の先祖の子は、並びで上の見える兄弟の下に描かない
//! (Windows 実機 guest/clipsib.golden)。

use sake_gdi32_core::surface::Region;
use sake_geom::Point;
use sake_raster::gdi::region::{Mode, combine_scanline};
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::paints::local;
use crate::styles::WS_CLIPSIBLINGS;
use crate::window::Window;

impl Windows {
    /// ウィンドウ `at` の占める所 (`origin` を左上にした座標): 形があれば形、無ければウィンドウの長方形。
    pub(super) fn footprint(&self, at: Hwnd, window: &Window, origin: Point<i32>) -> Region {
        let whole = local(window.window, origin);
        match self.shape(at) {
            Some(shape) => shape.offset(Point { x: whole.left, y: whole.top }).intersect(whole),
            None => Region::rect(whole),
        }
    }

    /// `hwnd` を覆う兄弟: `hwnd` と先祖のうち WS_CLIPSIBLINGS の子ごとに、親の子の並びで上にある見える子。
    fn covering(&self, hwnd: Hwnd) -> impl Iterator<Item = (Hwnd, &Window)> {
        core::iter::successors(Some(hwnd), |&at| self.parent_of(at)).flat_map(move |at| {
            let clipping = self.0.get(&at).filter(|window| window.style & WS_CLIPSIBLINGS != 0);
            let above = clipping.and_then(|_| self.parent_of(at)).and_then(|parent| self.0.get(&parent)).map_or(&[][..], |parent| {
                let end = parent.children.iter().position(|&child| child == at);
                end.and_then(|end| parent.children.get(..end)).unwrap_or_default()
            });
            above.iter().filter_map(|&child| self.0.get(&child).filter(|window| window.visible()).map(|window| (child, window)))
        })
    }

    /// `hwnd` を覆う兄弟があるか。
    ///
    /// # 契約
    /// - 後: [`Self::exposed`] が何かを除きうるなら真 @test(a_clipping_child_keeps_out_of_higher_siblings)
    #[must_use]
    pub fn covered(&self, hwnd: Hwnd) -> bool {
        self.covering(hwnd).next().is_some()
    }

    /// `region` (`origin` を左上にした座標) のうち、`hwnd` を覆う兄弟の外。
    ///
    /// # 契約
    /// - 後: `region` から覆う兄弟の占める所を除いた残り @test(a_clipping_child_keeps_out_of_higher_siblings) @test(sake::guests clipsib::the_default_host_matches_windows)
    #[must_use]
    pub fn exposed(&self, hwnd: Hwnd, region: Region, origin: Point<i32>) -> Region {
        self.covering(hwnd).fold(region, |left, (at, window)| combine_scanline(left.areas(), self.footprint(at, window, origin).areas(), Mode::Diff))
    }
}
