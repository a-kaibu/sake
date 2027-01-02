//! ウィンドウのクライアントの描ける所: 先祖のクライアントの中と、WS_CLIPCHILDREN の見える子の外。

use sake_gdi32_core::surface::{Area, Region};
use sake_geom::{Point, Size};
use sake_raster::gdi::region::{Mode, combine_scanline};
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::paints::local;
use crate::styles::{WS_CLIPCHILDREN, WS_CLIPSIBLINGS};
use crate::window::{Family, Window};

/// ウィンドウの DC が届く所。
#[derive(Debug)]
pub struct DcReach {
    /// 面を借りる親。
    pub lender: Option<Hwnd>,
    /// DC が描ける所 (ウィンドウのクライアントの座標)。`None` は狭めない。
    pub seen: Option<Region>,
    /// DC に置くシステムの領域。
    pub system: Option<Region>,
}

impl Windows {
    /// クラスが CS_PARENTDC かが `parent_dc` のウィンドウ `hwnd` の、システムの領域を `system` にする DC が届く所。親の面を借りる子では、
    /// 子の見える所の全体を描き直す `system` は限りにしない (親のクライアント全体まで描ける。Windows 実機 guest/parentdc.golden)。
    ///
    /// # 契約
    /// - 後: 借りる子は [`Self::lender`] と [`Self::lent_part`]、他は借りずに [`Self::visible_part`] @test(a_parent_dc_child_borrows_its_parent)
    #[must_use]
    pub fn dc_reach(&self, hwnd: Hwnd, parent_dc: bool, system: Option<Region>) -> DcReach {
        let Some(lender) = self.lender(hwnd).filter(|_| parent_dc) else {
            return DcReach { lender: None, seen: self.visible_part(hwnd), system };
        };
        let whole = self.child_area(hwnd).map(Region::rect);
        DcReach { lender: Some(lender), seen: self.lent_part(hwnd), system: if system == whole { None } else { system } }
    }

    /// 子のウィンドウ `hwnd` のクライアントのうち描ける所 (子のクライアントの座標): 全ての先祖のクライアントの中。隠れた子は空。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウか、親の無いウィンドウ (描ける範囲を狭めない) なら `None`
    /// - 後: 自分か先祖のどれかが隠れていれば空、他は子のクライアントと全ての先祖のクライアントの重なり @test(the_surfaces_follow_the_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub fn child_area(&self, hwnd: Hwnd) -> Option<Area> {
        let window = self.0.get(&hwnd)?;
        let Family::Child { parent, .. } = window.family else { return None };
        if !self.shown(hwnd) {
            return Some(Area::at(Point { x: 0, y: 0 }, Size { width: 0, height: 0 }));
        }
        let origin = Point { x: window.client().left, y: window.client().top };
        Some(self.within_family(local(window.client(), origin), parent, origin))
    }

    /// `area` のうち、ウィンドウ `from` とその先祖の全てのクライアントの中 (`origin` を左上にした座標)。
    fn within_family(&self, area: Area, from: Hwnd, origin: Point<i32>) -> Area {
        let mut area = area;
        let mut above = Some(from);
        while let Some(entry) = above.and_then(|next| self.0.get(&next)) {
            area = area.intersect(local(entry.client(), origin));
            above = match entry.family {
                Family::Child { parent, .. } => Some(parent),
                Family::Top | Family::Owned { .. } => None,
            };
        }
        area
    }

    /// `region` (ウィンドウ `hwnd` のクライアントの座標) のうち、子なら見えている所 ([`Self::child_area`])、WS_CLIPCHILDREN のウィンドウなら
    /// 見える子の下を除いた所、どちらも覆う兄弟の外 ([`Self::exposed`]。Windows 実機 guest/formshow.golden: クライアントを覆う子のあるフォームには WM_PAINT は来るが、rcPaint は空)。
    ///
    /// # 契約
    /// - 後: 子なら `region` と見えている所の重なりから覆う兄弟を除いた所、他は `region`。WS_CLIPCHILDREN があれば、そこから見える子のウィンドウの長方形を除いた残り @test(the_surfaces_follow_the_windows) @test(sake::guests formshow::the_default_host_matches_windows)
    #[must_use]
    pub fn uncovered(&self, hwnd: Hwnd, region: Region) -> Region {
        let mut left = match self.child_area(hwnd) {
            Some(area) => region.intersect(area),
            None => region,
        };
        if let Some(shape) = self.client_shape(hwnd) {
            left = left.intersect_region(&shape);
        }
        let Some(window) = self.0.get(&hwnd) else { return left };
        let origin = Point { x: window.client().left, y: window.client().top };
        left = self.exposed(hwnd, left, origin);
        if window.style & WS_CLIPCHILDREN == 0 {
            return left;
        }
        for (at, child) in window.children.iter().filter_map(|&at| self.0.get(&at).map(|child| (at, child))).filter(|(_, child)| child.visible()) {
            let taken = self.footprint(at, child, origin);
            left = combine_scanline(left.areas(), taken.areas(), Mode::Diff);
        }
        left
    }

    /// クラスが CS_PARENTDC の子 `hwnd` の DC が面を借りる親。子が WS_CLIPSIBLINGS か WS_CLIPCHILDREN を持てば自分だけに描く
    /// (Windows 実機 guest/parentdc.golden)。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウ、子でないウィンドウ、上の様式のある子は `None`
    /// - 後: 親 @test(a_parent_dc_child_borrows_its_parent)
    #[must_use]
    pub fn lender(&self, hwnd: Hwnd) -> Option<Hwnd> {
        let window = self.0.get(&hwnd)?;
        let Family::Child { parent, .. } = window.family else { return None };
        (window.style & (WS_CLIPSIBLINGS | WS_CLIPCHILDREN) == 0).then_some(parent)
    }

    /// 面を親に借りる子 `hwnd` の DC が描ける所 (子のクライアントの座標): 親のクライアントと、その全ての先祖のクライアントの中。親の
    /// WS_CLIPCHILDREN は子を除かない (guest/parentdc.golden の clipchildren)。隠れた子は空。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウか親の無いウィンドウは `None`
    /// - 後: 親の描ける所を子の座標にした領域 @test(a_parent_dc_child_borrows_its_parent)
    #[must_use]
    pub fn lent_part(&self, hwnd: Hwnd) -> Option<Region> {
        let window = self.0.get(&hwnd)?;
        let Family::Child { parent, .. } = window.family else { return None };
        if !self.shown(hwnd) {
            return Some(Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: 0, height: 0 })));
        }
        let origin = Point { x: window.client().left, y: window.client().top };
        let outer = self.0.get(&parent)?;
        let area = Region::rect(self.within_family(local(outer.client(), origin), parent, origin));
        let area = self.exposed(hwnd, area, origin);
        Some(match self.client_shape(hwnd) {
            Some(shape) => area.intersect_region(&shape),
            None => area,
        })
    }

    /// ウィンドウ `hwnd` のクライアントのうち描ける所。狭める物 (子の見える範囲と、WS_CLIPCHILDREN の見える子) が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: なし (`None` は狭めない答え)
    /// - 後: 子か、見える子のある WS_CLIPCHILDREN のウィンドウなら、クライアントの全体を [`Self::uncovered`] で狭めた所、他は `None` @test(the_surfaces_follow_the_windows) @test(sake::guests formshow::the_default_host_matches_windows)
    #[must_use]
    pub fn visible_part(&self, hwnd: Hwnd) -> Option<Region> {
        let window = self.0.get(&hwnd)?;
        let clipped = window.style & WS_CLIPCHILDREN != 0 && window.children.iter().any(|child| self.0.get(child).is_some_and(Window::visible));
        if !clipped && self.child_area(hwnd).is_none() && self.client_shape(hwnd).is_none() && !self.covered(hwnd) {
            return None;
        }
        let Size { width, height } = window.client().size();
        Some(self.uncovered(hwnd, Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }))))
    }
}
