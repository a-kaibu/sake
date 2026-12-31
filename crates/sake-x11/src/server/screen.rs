//! 画面の画素。ウィンドウに描いた画素と背景を持ち、`GetImage` でウィンドウから読み戻せるようにする。
//!
//! sake が計算できない所 (字の画素、模様の背景、縁、動いたウィンドウの中身) は覚えておき、そこを読む要求は扱わない。

use sake_geom::{Point, Rect, Size};

use super::id::WindowId;
use super::image::{Paint, Picture};
use super::{Fail, Server};
use crate::region::Region;

/// ウィンドウの背景。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Background {
    /// 塗り直さない。見えるようになった所には、前に出ていた画素が残る。
    #[default]
    None,
    Pixel(u32),
    /// pixmap の模様か、親の背景。画素は持たない。
    Pattern,
}

/// 何も描いていない画面。全ての点の中身は分からない。
pub(super) fn blank(size: Size<u16>) -> Picture {
    let mut screen = Picture::new(size, 24);
    screen.lose(&Region::new(screen.bounds()));
    screen
}

impl Server {
    /// `drawn` (ウィンドウの中の座標) の見えている所の中身は分からない。
    pub(super) fn smudge(&mut self, window: WindowId, drawn: &Region) {
        let seen = self.seen(window, drawn);
        self.pixels.lose(&seen);
    }

    /// `drawn` (ウィンドウの中の座標) の見えている所に、`paint` で `over` の画素を合わせる。`over` には中の座標を渡す。
    pub(super) fn ink(&mut self, window: WindowId, drawn: &Region, paint: Paint, over: impl Fn(Point<i32>) -> u32) -> Result<(), Fail> {
        let seen = self.seen(window, drawn);
        let origin = self.windows.origin(window);
        self.pixels.draw(&seen, paint, |at| over(Point { x: at.x.saturating_sub(origin.x), y: at.y.saturating_sub(origin.y) }))
    }

    /// `area` (画面の座標) を `window` の背景で塗る。
    pub(super) fn lay_background(&mut self, window: WindowId, area: &Region) -> Result<(), Fail> {
        let Some(background) = self.windows.get(window).map(|window| window.background) else { return Ok(()) };
        match background {
            Background::Pixel(pixel) => self.pixels.draw(area, Paint::default(), |_| pixel),
            Background::None => Ok(()),
            Background::Pattern => {
                self.pixels.lose(area);
                Ok(())
            }
        }
    }

    /// ウィンドウの並びが変わった後、前の画素が残らない所を忘れる。`moved` は大きさか場所の変わったウィンドウ。どの
    /// ウィンドウの中でもない所 (縁) も忘れる。
    pub(super) fn forget_pixels(&mut self, moved: &[WindowId]) {
        let mut inside = Region::default();
        for id in self.windows.subtree(super::ROOT) {
            let visible = self.windows.visible(id);
            if moved.contains(&id) {
                self.pixels.lose(&visible);
            }
            inside = inside.union(&visible);
        }
        let outside = Region::new(self.pixels.bounds()).subtract(&inside);
        self.pixels.lose(&outside);
    }

    /// ウィンドウの中の `area` に写っている画面の画素。ウィンドウが見えうる状態でなく、または `area` が縁の外か画面の外に
    /// はみ出れば `None`。
    pub(super) fn shown_area(&self, window: WindowId, area: Rect<i32>) -> Option<Rect<i32>> {
        self.windows.visibility(window)?;
        let found = self.windows.get(window)?;
        let origin = self.windows.origin(window);
        let border = found.border;
        let within = area.left >= border.saturating_neg() && area.top >= border.saturating_neg() && area.right <= found.size.width.saturating_add(border) && area.bottom <= found.size.height.saturating_add(border);
        let shown = area.wrapped(origin);
        let screen = self.pixels.bounds();
        (within && shown.left >= screen.left && shown.top >= screen.top && shown.right <= screen.right && shown.bottom <= screen.bottom).then_some(shown)
    }
}
