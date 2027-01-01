//! ウィンドウの画面に在る所 (SetWindowRgn の領域)。ホストへは画面と一緒に渡し、枠を含むウィンドウの DC もここで切る。

use sake_geom::Rect;
use sake_num::Clamped as _;
use sake_winapi::args::Hwnd;

use super::WindowSurfaces;
use crate::surface::Region;

impl WindowSurfaces {
    /// いちばん上のウィンドウ `hwnd` の画面に在る所を `shape` (クライアントの座標。`None` は全体) にし、描いてある画素をもう一度見せる。
    ///
    /// # 契約
    /// - 後: [`WindowSurfaces::shaped`] は `shape`。無いウィンドウと子は何も変えない @test(a_shape_travels_with_the_screen)
    pub fn shape(&mut self, hwnd: Hwnd, shape: Option<Region>) {
        if self.windows.get(&hwnd).is_none_or(|surface| surface.parent.is_some()) {
            return;
        }
        match shape {
            Some(shape) => drop(self.shapes.insert(hwnd, shape)),
            None => drop(self.shapes.remove(&hwnd)),
        }
        self.redraw_same(hwnd);
    }

    /// ウィンドウ `hwnd` の画面に在る所。
    #[must_use]
    pub fn shaped(&self, hwnd: Hwnd) -> Option<&Region> {
        self.shapes.get(&hwnd)
    }

    /// 画面と一緒にホストへ渡す、画面に在る所の長方形の並び。
    pub(super) fn outline(&self, hwnd: Hwnd) -> Option<Box<[Rect<i32>]>> {
        self.shaped(hwnd).map(|region| region.areas().iter().map(|area| Rect { left: i32::clamped(area.left), top: i32::clamped(area.top), right: i32::clamped(area.right), bottom: i32::clamped(area.bottom) }).collect())
    }
}
