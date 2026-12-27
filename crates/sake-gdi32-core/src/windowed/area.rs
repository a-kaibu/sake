//! DC の描ける所: 面の並びと、画面に入る所。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Hwnd;

use super::{Pane, Reach, WindowSurfaces};
use crate::surface::{Area, Depth, Layout, Region};
use crate::window::screen_from;

/// 長方形 `client` の面の並び (32 ビット、上から下への行)。
///
/// # 契約
/// - 拒む: 大きさが 0 か大きすぎれば `None`
/// - 後: `client` の大きさの、上から下への行の 32 ビットの面の並び @test(the_gui_scenario_matches_windows)
pub(super) fn layout_of(client: Rect<i32>) -> Option<Layout> {
    let (width, height) = client.size();
    let width = i32::try_from(width).ok()?;
    let height = i32::try_from(height).ok()?;
    Layout::new(Size { width, height: height.checked_neg()? }, Depth::Rgb32)
}

impl WindowSurfaces {
    /// ウィンドウ `hwnd` の DC で描けるか: 自分と親から上の全てが見えるか、様式の書き換えで隠した前からの DC か。
    fn drawable(&self, hwnd: Hwnd) -> bool {
        if self.keeps_dc(hwnd) {
            return true;
        }
        let mut next = Some(hwnd);
        while let Some(at) = next {
            match self.windows.get(&at) {
                Some(window) if window.reach == Reach::Shown => next = window.parent,
                _ => return false,
            }
        }
        true
    }

    /// DC のウィンドウ `hwnd` の、今描ける面の並び。
    ///
    /// 見えないウィンドウ、クライアントの大きさが 0 のウィンドウ、壊した後も残るクラスの DC の指すウィンドウは、描けるところの無い
    /// [`Layout::EMPTY`] (Windows 実機 guest/classdc.golden: 隠れたウィンドウの DC の GetClipBox は NULLREGION と空の矩形)。
    /// 様式の書き換えで隠した直後だけは、前に得た DC でまだ描ける (guest/restyle.golden)。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウと、様式の書き換えで隠して DC の範囲を作り直していないウィンドウの、クライアントの面の並び。他は空の並び @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
    #[must_use]
    pub fn layout(&self, pane: Pane) -> Layout {
        self.rect(pane).filter(|_| self.drawable(pane.window())).and_then(layout_of).absent(Absent::NotFound, Layout::EMPTY)
    }

    /// ウィンドウ `window` のクライアント域の大きさ。見えていないウィンドウでも答える。
    ///
    /// # 契約
    /// - 拒む: 面の無いウィンドウか、大きさが 0 なら `None`
    /// - 後: クライアント域の幅と高さ @test(sake::guests gdipvis::the_default_host_matches_windows)
    #[must_use]
    pub fn client_extent(&self, window: Hwnd) -> Option<Size<u32>> {
        let layout = self.rect(Pane::Client(window)).and_then(layout_of)?;
        Some(Size { width: layout.width(), height: layout.height() })
    }

    /// 部分 `pane` の画面の座標の長方形。
    pub(super) fn rect(&self, pane: Pane) -> Option<Rect<i32>> {
        let surface = self.windows.get(&pane.window())?;
        match pane {
            Pane::Client(_) => Some(surface.client),
            Pane::Whole(hwnd) => self.frames.get(&hwnd).map(|layer| layer.rect),
        }
    }

    /// DC のウィンドウ `hwnd` の、今描ける範囲 (クライアントの座標): 面 ([`WindowSurfaces::layout`]) のうち画面に入る所。ウィンドウの DC は
    /// 画面からはみ出さない (Windows 実機 guest/fulldraw.golden の dc)。
    ///
    /// # 契約
    /// - 後: 面の全体と画面の重なり @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
    #[must_use]
    pub fn area(&self, pane: Pane) -> Area {
        let bounds = self.layout(pane).bounds();
        self.screen_area(pane).map(|screen| bounds.intersect(screen)).absent(Absent::NotFound, bounds)
    }

    /// 画面の全体を、ウィンドウ `hwnd` のクライアントの座標にしたもの。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 左上がクライアントの左上の負、大きさが画面の大きさの矩形 @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    fn screen_area(&self, pane: Pane) -> Option<Area> {
        let (left, top) = self.origin(pane)?;
        let (width, height) = self.screen.size();
        Some(screen_from(Point { x: left, y: top }, Size { width, height }))
    }

    /// 領域 `region` (ウィンドウ `hwnd` のクライアントの座標) の、画面に入る所。ウィンドウの DC も BeginPaint の更新の矩形も画面から
    /// はみ出さない (Windows 実機 guest/fulldraw.golden の dc・paint)。
    ///
    /// # 契約
    /// - 後: `region` と、画面をクライアントの座標にしたものの重なり。無いウィンドウは `region` のまま @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    pub fn on_screen(&self, hwnd: Hwnd, region: &Region) -> Region {
        self.screen_area(Pane::Client(hwnd)).map(|screen| region.intersect(screen)).absent_with(Absent::NotFound, || region.clone())
    }

    /// 部分 `pane` の左上の画面の座標。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 部分の左上の (x, y) @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests windc::the_default_host_matches_windows)
    #[must_use]
    pub fn origin(&self, pane: Pane) -> Option<(i32, i32)> {
        self.rect(pane).map(|rect| (rect.left, rect.top))
    }
}
