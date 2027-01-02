//! ウィンドウの領域 (SetWindowRgn): ウィンドウのうち画面に在る所。ウィンドウの左上を原点にした座標で持つ。全く透ける重ねるウィンドウも持つ。
//!
//! 領域の外は描けず、画面の点も当たらない。子は、自分と全ての先祖の領域の中にだけ在る (Windows 実機 guest/windowrgn.golden)。

use sake_gdi32_core::surface::Region;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_host::screen::Viewer;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::window::Family;

/// 領域を持つウィンドウの領域と、全く透けて画面の点が当たらないウィンドウ。
#[derive(Debug, Default, Save)]
pub(super) struct Shapes {
    regions: BTreeMap<Hwnd, Region>,
    clear: BTreeMap<Hwnd, ()>,
    /// DWMWA_CLOAK で隠したウィンドウ。
    cloaked: BTreeMap<Hwnd, ()>,
}

impl Shapes {
    /// 壊したウィンドウ `hwnd` の領域を忘れる。
    pub(super) fn forget(&mut self, hwnd: Hwnd) {
        self.regions.remove(&hwnd);
        self.clear.remove(&hwnd);
        self.cloaked.remove(&hwnd);
    }
}

/// `set` の `hwnd` を、`on` なら足し、そうでなければ外す。
fn mark(set: &mut BTreeMap<Hwnd, ()>, hwnd: Hwnd, on: bool) {
    if on {
        set.insert(hwnd, ());
    } else {
        set.remove(&hwnd);
    }
}

/// `to` の原点から見た `from` の点。
fn from_origin(from: Point<i32>, to: Point<i32>) -> Point<i64> {
    let side = |from: i32, to: i32| i64::from(from).saturating_sub(i64::from(to));
    Point { x: side(from.x, to.x), y: side(from.y, to.y) }
}

impl Windows {
    /// ウィンドウ `hwnd` の領域。
    #[must_use]
    pub fn shape(&self, hwnd: Hwnd) -> Option<&Region> {
        self.1.regions.get(&hwnd)
    }

    /// ウィンドウ `hwnd` の領域を `shape` にする (`None` は長方形の全体)。無いウィンドウは何もしない。
    pub fn set_shape(&mut self, hwnd: Hwnd, shape: Option<Region>) {
        match shape.filter(|_| self.0.contains_key(&hwnd)) {
            Some(shape) => drop(self.1.regions.insert(hwnd, shape)),
            None => drop(self.1.regions.remove(&hwnd)),
        }
    }

    /// ウィンドウ `hwnd` が全く透けるか (`clear`) を覚える。無いウィンドウは何もしない。
    pub fn set_clear(&mut self, hwnd: Hwnd, clear: bool) {
        let present = self.0.contains_key(&hwnd);
        mark(&mut self.1.clear, hwnd, clear && present);
    }

    /// ウィンドウ `hwnd` を DWM に隠させる (`cloaked` が偽なら戻す)。無いウィンドウは何もしない。
    pub fn set_cloaked(&mut self, hwnd: Hwnd, cloaked: bool) {
        let present = self.0.contains_key(&hwnd);
        mark(&mut self.1.cloaked, hwnd, cloaked && present);
    }

    /// ウィンドウ `hwnd` が、自分か親か持ち主が隠されて画面に出ないか。
    ///
    /// # 契約
    /// - 後: 親と持ち主の鎖のどれかが隠されていれば真 (Windows 実機 guest/cloak.golden) @test(a_cloaked_window_veils_its_children_and_owned)
    #[must_use]
    pub fn veiled(&self, hwnd: Hwnd) -> bool {
        let mut next = Some(hwnd);
        while let Some(at) = next {
            if self.1.cloaked.contains_key(&at) {
                return true;
            }
            next = None;
            if let Some(window) = self.0.get(&at) {
                next = match window.family {
                    Family::Child { parent, .. } => Some(parent),
                    Family::Owned { owner, .. } => Some(owner),
                    Family::Top => None,
                };
            }
        }
        false
    }

    /// 隠し方の変わったいちばん上のウィンドウの面を、画面へ見せ直す。
    ///
    /// # 契約
    /// - 後: 子でないウィンドウの面の隠し方は [`Windows::veiled`] @test(sake::guests cloak::the_default_host_matches_windows)
    pub fn show_veils(&self, surfaces: &mut WindowSurfaces, viewer: &mut Viewer<'_>) {
        let mut tops = Vec::new();
        for (&hwnd, window) in &self.0 {
            match window.family {
                Family::Child { .. } => {}
                Family::Owned { .. } | Family::Top => tops.push(hwnd),
            }
        }
        for hwnd in tops {
            if surfaces.veil(hwnd, self.veiled(hwnd)) {
                surfaces.present(viewer, hwnd);
            }
        }
    }

    /// 画面の点 `at` が、ウィンドウ `hwnd` の長方形の中で、領域があればその中で、全く透けるウィンドウでも隠されてもいないか。
    ///
    /// # 契約
    /// - 後: 無いウィンドウと全く透けるウィンドウと隠されたウィンドウは偽 @test(a_shaped_window_covers_only_its_region) @test(a_clear_window_covers_nothing)
    #[must_use]
    pub fn covers(&self, hwnd: Hwnd, at: Point<i32>) -> bool {
        let Some(window) = self.0.get(&hwnd).filter(|window| window.window.contains(at) && !self.1.clear.contains_key(&hwnd) && !self.veiled(hwnd)) else { return false };
        let origin = Point { x: window.window.left, y: window.window.top };
        self.shape(hwnd).is_none_or(|shape| shape.contains(from_origin(at, origin)))
    }

    /// ウィンドウ `hwnd` のクライアントのうち、自分と先祖の領域の中の所 (クライアントの座標)。どれにも領域が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 領域のある全てのウィンドウの領域の重なり @test(a_child_is_inside_every_region_above_it)
    #[must_use]
    pub fn client_shape(&self, hwnd: Hwnd) -> Option<Region> {
        let client = self.0.get(&hwnd)?.client();
        let origin = Point { x: client.left, y: client.top };
        let mut inside: Option<Region> = None;
        let mut next = Some(hwnd);
        while let Some((at, window)) = next.and_then(|at| self.0.get(&at).map(|window| (at, window))) {
            if let Some(shape) = self.shape(at) {
                let moved = shape.offset(from_origin(Point { x: window.window.left, y: window.window.top }, origin));
                inside = Some(match inside {
                    Some(held) => held.intersect_region(&moved),
                    None => moved,
                });
            }
            next = match window.family {
                Family::Child { parent, .. } => Some(parent),
                Family::Top | Family::Owned { .. } => None,
            };
        }
        inside
    }
}

#[cfg(test)]
mod tests;
